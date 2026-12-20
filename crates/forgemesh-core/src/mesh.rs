//! Core polygon mesh with support for n-gons, UVs, pins, seams, vertex colors, and bone weights.

use crate::math::{Aabb, Color, Mat4, Vec2, Vec3};
use std::collections::{HashMap, HashSet, VecDeque};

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
    pub pinned_uvs: Vec<bool>,
    pub uv_seams: Vec<(usize, usize)>,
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
            pinned_uvs: vec![false; n],
            uv_seams: Vec::new(),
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
            pinned_uvs: Vec::new(),
            uv_seams: Vec::new(),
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
        if self.pinned_uvs.len() != n {
            self.pinned_uvs.resize(n, false);
        }
    }

    fn is_pinned(&self, idx: usize) -> bool {
        self.pinned_uvs.get(idx).copied().unwrap_or(false)
    }

    fn norm_edge(a: usize, b: usize) -> (usize, usize) {
        if a < b { (a, b) } else { (b, a) }
    }

    fn uv_islands(&self) -> Vec<Vec<usize>> {
        let n = self.vertices.len();
        if n == 0 {
            return Vec::new();
        }
        let seam_set: HashSet<(usize, usize)> = self.uv_seams.iter().copied().collect();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for face in &self.faces {
            let flen = face.len();
            if flen < 2 { continue; }
            for i in 0..flen {
                let a = face[i];
                let b = face[(i + 1) % flen];
                if a < n && b < n && !seam_set.contains(&Self::norm_edge(a, b)) {
                    adj[a].push(b);
                    adj[b].push(a);
                }
            }
        }
        let mut visited = vec![false; n];
        let mut islands = Vec::new();
        for start in 0..n {
            if visited[start] { continue; }
            let mut q = VecDeque::new();
            let mut island = Vec::new();
            visited[start] = true;
            q.push_back(start);
            while let Some(u) = q.pop_front() {
                island.push(u);
                for &v in &adj[u] {
                    if !visited[v] {
                        visited[v] = true;
                        q.push_back(v);
                    }
                }
            }
            islands.push(island);
        }
        islands
    }

    pub fn generate_box_uvs(&mut self) {
        let bounds = self.bounds();
        let size = bounds.size();
        let sx = size.x.max(1e-4);
        let sy = size.y.max(1e-4);
        let sz = size.z.max(1e-4);
        let normals = self.compute_vertex_normals();
        self.ensure_attributes();
        for (i, &v) in self.vertices.iter().enumerate() {
            if self.is_pinned(i) { continue; }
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

    // ========================================================================
    // 4. BLENDER UV EDITING SUITE (All 18 Operations)
    // ========================================================================

    pub fn uv_unwrap(&mut self) {
        self.ensure_attributes();
        let islands = self.uv_islands();
        let normals = self.compute_vertex_normals();
        for island in &islands {
            let mut avg_n = Vec3::ZERO;
            let mut center = Vec3::ZERO;
            for &vi in island {
                avg_n += normals.get(vi).copied().unwrap_or(Vec3::Y);
                center += self.vertices[vi];
            }
            if island.is_empty() { continue; }
            center = center / (island.len() as f32);
            let n = if avg_n.length() > 1e-4 { avg_n.normalize() } else { Vec3::Y };
            let ref_up = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            let tangent = ref_up.cross(n).normalize();
            let bitangent = n.cross(tangent).normalize();
            for &vi in island {
                if self.is_pinned(vi) { continue; }
                let d = self.vertices[vi] - center;
                self.uvs[vi] = Vec2::new(d.dot(tangent), d.dot(bitangent));
            }
        }
        self.uv_minimize_stretch(6);
        self.uv_pack_islands();
    }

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
            if self.is_pinned(i) { continue; }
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

    pub fn uv_unwrap_cube(&mut self, cube_size: f32) {
        self.ensure_attributes();
        let cs = cube_size.max(0.05);
        let b = self.bounds();
        let c = b.center();
        let normals = self.compute_vertex_normals();
        for (i, &v) in self.vertices.iter().enumerate() {
            if self.is_pinned(i) { continue; }
            let p = (v - c) / cs;
            let n = normals.get(i).copied().unwrap_or(Vec3::Y);
            let (ax, ay, az) = (n.x.abs(), n.y.abs(), n.z.abs());
            let (u, w) = if ay >= ax && ay >= az {
                (p.x + 0.5, p.z + 0.5)
            } else if ax >= az {
                (p.z + 0.5, p.y + 0.5)
            } else {
                (p.x + 0.5, p.y + 0.5)
            };
            self.uvs[i] = Vec2::new(u, w);
        }
    }

    pub fn uv_unwrap_planar(&mut self, axis: u8) {
        self.ensure_attributes();
        let b = self.bounds();
        let sz = b.size();
        let (sx, sy, s_z) = (sz.x.max(1e-4), sz.y.max(1e-4), sz.z.max(1e-4));
        for (i, &v) in self.vertices.iter().enumerate() {
            if self.is_pinned(i) { continue; }
            let (u, w) = match axis {
                0 => ((v.z - b.min.z) / s_z, (v.y - b.min.y) / sy),
                1 => ((v.x - b.min.x) / sx, (v.z - b.min.z) / s_z),
                _ => ((v.x - b.min.x) / sx, (v.y - b.min.y) / sy),
            };
            self.uvs[i] = Vec2::new(0.04 + u.clamp(0.0, 1.0) * 0.92, 0.04 + w.clamp(0.0, 1.0) * 0.92);
        }
    }

    pub fn uv_unwrap_cylindrical(&mut self) {
        self.ensure_attributes();
        let b = self.bounds();
        let c = b.center();
        let sy = (b.max.y - b.min.y).max(1e-4);
        for (i, &v) in self.vertices.iter().enumerate() {
            if self.is_pinned(i) { continue; }
            let dx = v.x - c.x;
            let dz = v.z - c.z;
            let u = dx.atan2(dz) / (2.0 * std::f32::consts::PI) + 0.5;
            let w = (v.y - b.min.y) / sy;
            self.uvs[i] = Vec2::new(0.02 + u.clamp(0.0, 1.0) * 0.96, 0.02 + w.clamp(0.0, 1.0) * 0.96);
        }
    }

    pub fn uv_unwrap_spherical(&mut self) {
        self.ensure_attributes();
        let c = self.bounds().center();
        for (i, &v) in self.vertices.iter().enumerate() {
            if self.is_pinned(i) { continue; }
            let d = (v - c).normalize();
            let u = d.x.atan2(d.z) / (2.0 * std::f32::consts::PI) + 0.5;
            let w = 1.0 - d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
            self.uvs[i] = Vec2::new(0.02 + u.clamp(0.0, 1.0) * 0.96, 0.02 + w.clamp(0.0, 1.0) * 0.96);
        }
    }

    pub fn uv_project_from_view(&mut self, cam_right: Vec3, cam_up: Vec3) {
        self.ensure_attributes();
        if self.vertices.is_empty() { return; }
        let r = if cam_right.length() > 1e-4 { cam_right.normalize() } else { Vec3::X };
        let u_ax = if cam_up.length() > 1e-4 { cam_up.normalize() } else { Vec3::Y };
        let mut min_u = f32::MAX;
        let mut max_u = f32::MIN;
        let mut min_v = f32::MAX;
        let mut max_v = f32::MIN;
        let proj: Vec<Vec2> = self.vertices.iter().map(|&v| {
            let pu = v.dot(r);
            let pv = v.dot(u_ax);
            min_u = min_u.min(pu); max_u = max_u.max(pu);
            min_v = min_v.min(pv); max_v = max_v.max(pv);
            Vec2::new(pu, pv)
        }).collect();
        let span = (max_u - min_u).max(max_v - min_v).max(1e-4);
        for (i, p) in proj.into_iter().enumerate() {
            if self.is_pinned(i) { continue; }
            self.uvs[i] = Vec2::new(
                0.04 + ((p.x - min_u) / span) * 0.92,
                0.04 + ((p.y - min_v) / span) * 0.92,
            );
        }
    }

    pub fn uv_pack_islands(&mut self) {
        self.ensure_attributes();
        let islands = self.uv_islands();
        if islands.len() <= 1 {
            self.uv_pack_normalize();
            return;
        }
        let cols = (islands.len() as f32).sqrt().ceil() as usize;
        let rows = (islands.len() + cols - 1) / cols.max(1);
        let pad = 0.02f32;
        let cell_w = (1.0 - pad * (cols as f32 + 1.0)) / (cols as f32);
        let cell_h = (1.0 - pad * (rows as f32 + 1.0)) / (rows as f32);

        for (idx, island) in islands.iter().enumerate() {
            let (mut min_u, mut max_u) = (f32::MAX, f32::MIN);
            let (mut min_v, mut max_v) = (f32::MAX, f32::MIN);
            for &vi in island {
                let uv = self.uvs[vi];
                min_u = min_u.min(uv.x); max_u = max_u.max(uv.x);
                min_v = min_v.min(uv.y); max_v = max_v.max(uv.y);
            }
            let du = (max_u - min_u).max(1e-4);
            let dv = (max_v - min_v).max(1e-4);
            let scale = (cell_w / du).min(cell_h / dv);
            let col = idx % cols;
            let row = idx / cols;
            let ox = pad + (col as f32) * (cell_w + pad);
            let oy = pad + (row as f32) * (cell_h + pad);
            for &vi in island {
                if self.is_pinned(vi) { continue; }
                let uv = self.uvs[vi];
                self.uvs[vi] = Vec2::new(ox + (uv.x - min_u) * scale, oy + (uv.y - min_v) * scale);
            }
        }
    }

    pub fn uv_average_islands_scale(&mut self) {
        self.ensure_attributes();
        let islands = self.uv_islands();
        if islands.is_empty() { return; }

        let mut vert_to_island = vec![0usize; self.vertices.len()];
        for (ii, isl) in islands.iter().enumerate() {
            for &vi in isl {
                vert_to_island[vi] = ii;
            }
        }

        let mut area_3d = vec![0.0f32; islands.len()];
        let mut area_uv = vec![0.0f32; islands.len()];
        for face in &self.faces {
            if face.len() < 3 { continue; }
            let ii = vert_to_island[face[0]];
            let p0 = self.vertices[face[0]];
            let u0 = self.uvs[face[0]];
            for k in 1..(face.len() - 1) {
                let p1 = self.vertices[face[k]];
                let p2 = self.vertices[face[k + 1]];
                area_3d[ii] += 0.5 * (p1 - p0).cross(p2 - p0).length();
                let u1 = self.uvs[face[k]];
                let u2 = self.uvs[face[k + 1]];
                let cross2d = (u1.x - u0.x) * (u2.y - u0.y) - (u1.y - u0.y) * (u2.x - u0.x);
                area_uv[ii] += 0.5 * cross2d.abs();
            }
        }

        let total_3d: f32 = area_3d.iter().sum();
        let total_uv: f32 = area_uv.iter().sum();
        if total_3d < 1e-6 || total_uv < 1e-6 { return; }
        let target_density = (total_uv / total_3d).sqrt();

        for (ii, isl) in islands.iter().enumerate() {
            if area_3d[ii] < 1e-6 || area_uv[ii] < 1e-6 { continue; }
            let cur_density = (area_uv[ii] / area_3d[ii]).sqrt();
            let factor = (target_density / cur_density).clamp(0.2, 5.0);
            let mut c = Vec2::ZERO;
            for &vi in isl { c = Vec2::new(c.x + self.uvs[vi].x, c.y + self.uvs[vi].y); }
            let n = isl.len().max(1) as f32;
            c = Vec2::new(c.x / n, c.y / n);
            for &vi in isl {
                if self.is_pinned(vi) { continue; }
                let uv = self.uvs[vi];
                self.uvs[vi] = Vec2::new(c.x + (uv.x - c.x) * factor, c.y + (uv.y - c.y) * factor);
            }
        }
    }

    pub fn uv_minimize_stretch(&mut self, iterations: usize) {
        self.ensure_attributes();
        let n = self.vertices.len();
        if n == 0 { return; }
        let seam_set: HashSet<(usize, usize)> = self.uv_seams.iter().copied().collect();
        let mut adj: Vec<Vec<(usize, f32)>> = vec![Vec::new(); n];
        for face in &self.faces {
            let fl = face.len();
            if fl < 2 { continue; }
            for i in 0..fl {
                let a = face[i];
                let b = face[(i + 1) % fl];
                if a < n && b < n && !seam_set.contains(&Self::norm_edge(a, b)) {
                    let w = 1.0 / self.vertices[a].distance(self.vertices[b]).max(0.01);
                    adj[a].push((b, w));
                    adj[b].push((a, w));
                }
            }
        }
        for _ in 0..iterations.clamp(1, 24) {
            let prev = self.uvs.clone();
            for i in 0..n {
                if self.is_pinned(i) || adj[i].is_empty() { continue; }
                let mut sum_u = 0.0f32;
                let mut sum_v = 0.0f32;
                let mut w_sum = 0.0f32;
                for &(nb, w) in &adj[i] {
                    sum_u += prev[nb].x * w;
                    sum_v += prev[nb].y * w;
                    w_sum += w;
                }
                if w_sum > 1e-6 {
                    let target = Vec2::new(sum_u / w_sum, sum_v / w_sum);
                    self.uvs[i] = Vec2::new(
                        prev[i].x * 0.6 + target.x * 0.4,
                        prev[i].y * 0.6 + target.y * 0.4,
                    );
                }
            }
        }
    }

    pub fn uv_pin(&mut self, indices: &[usize]) -> usize {
        self.ensure_attributes();
        let mut count = 0usize;
        if indices.is_empty() {
            let (mut min_u, mut max_u) = (f32::MAX, f32::MIN);
            let (mut min_v, mut max_v) = (f32::MAX, f32::MIN);
            for uv in &self.uvs {
                min_u = min_u.min(uv.x); max_u = max_u.max(uv.x);
                min_v = min_v.min(uv.y); max_v = max_v.max(uv.y);
            }
            let eps = 0.03;
            for (i, uv) in self.uvs.iter().enumerate() {
                if (uv.x - min_u).abs() <= eps || (uv.x - max_u).abs() <= eps
                    || (uv.y - min_v).abs() <= eps || (uv.y - max_v).abs() <= eps
                {
                    self.pinned_uvs[i] = true;
                    count += 1;
                }
            }
        } else {
            for &i in indices {
                if i < self.pinned_uvs.len() {
                    self.pinned_uvs[i] = true;
                    count += 1;
                }
            }
        }
        count
    }

    pub fn uv_unpin(&mut self) -> usize {
        self.ensure_attributes();
        let mut cleared = 0usize;
        for p in &mut self.pinned_uvs {
            if *p {
                *p = false;
                cleared += 1;
            }
        }
        cleared
    }

    pub fn uv_stitch(&mut self, threshold: f32) -> usize {
        self.ensure_attributes();
        let thr = threshold.clamp(0.002, 0.25);
        let thr2 = thr * thr;
        let n = self.uvs.len();
        let mut stitched = 0usize;
        for i in 0..n {
            if self.is_pinned(i) { continue; }
            for j in (i + 1)..n {
                if self.is_pinned(j) { continue; }
                let du = self.uvs[i].x - self.uvs[j].x;
                let dv = self.uvs[i].y - self.uvs[j].y;
                let d2 = du * du + dv * dv;
                if d2 > 1e-8 && d2 <= thr2 {
                    let mid = Vec2::new(
                        (self.uvs[i].x + self.uvs[j].x) * 0.5,
                        (self.uvs[i].y + self.uvs[j].y) * 0.5,
                    );
                    self.uvs[i] = mid;
                    self.uvs[j] = mid;
                    stitched += 1;
                }
            }
        }
        stitched
    }

    pub fn uv_mark_seam(&mut self, edges: &[(usize, usize)], sharp_angle_deg: f32) -> usize {
        let mut existing: HashSet<(usize, usize)> = self.uv_seams.iter().copied().collect();
        let before = existing.len();
        if !edges.is_empty() {
            for &(a, b) in edges {
                if a != b {
                    existing.insert(Self::norm_edge(a, b));
                }
            }
        } else {
            let cos_thresh = sharp_angle_deg.clamp(10.0, 170.0).to_radians().cos();
            let mut edge_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
            for (fi, face) in self.faces.iter().enumerate() {
                let fl = face.len();
                if fl < 2 { continue; }
                for i in 0..fl {
                    let e = Self::norm_edge(face[i], face[(i + 1) % fl]);
                    edge_faces.entry(e).or_default().push(fi);
                }
            }
            for (e, flist) in edge_faces {
                if flist.len() == 2 {
                    let n0 = self.face_normal(flist[0]);
                    let n1 = self.face_normal(flist[1]);
                    if n0.dot(n1) <= cos_thresh {
                        existing.insert(e);
                    }
                }
            }
        }
        let mut list: Vec<(usize, usize)> = existing.into_iter().collect();
        list.sort_unstable();
        let added = list.len().saturating_sub(before);
        self.uv_seams = list;
        added
    }

    pub fn uv_clear_seams(&mut self) -> usize {
        let count = self.uv_seams.len();
        self.uv_seams.clear();
        count
    }

    pub fn uv_reset(&mut self) {
        self.ensure_attributes();
        let corners = [
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
        ];
        for face in &self.faces {
            for (k, &vi) in face.iter().enumerate() {
                if vi < self.uvs.len() && !self.is_pinned(vi) {
                    self.uvs[vi] = corners[k % 4];
                }
            }
        }
    }

    pub fn uv_align(&mut self, axis: &str) {
        self.ensure_attributes();
        if self.uvs.is_empty() { return; }
        match axis.to_ascii_lowercase().as_str() {
            "u" | "x" => {
                let avg_u = self.uvs.iter().map(|uv| uv.x).sum::<f32>() / (self.uvs.len() as f32);
                for (i, uv) in self.uvs.iter_mut().enumerate() {
                    if !self.pinned_uvs.get(i).copied().unwrap_or(false) {
                        uv.x = avg_u;
                    }
                }
            }
            "v" | "y" => {
                let avg_v = self.uvs.iter().map(|uv| uv.y).sum::<f32>() / (self.uvs.len() as f32);
                for (i, uv) in self.uvs.iter_mut().enumerate() {
                    if !self.pinned_uvs.get(i).copied().unwrap_or(false) {
                        uv.y = avg_v;
                    }
                }
            }
            _ => {
                let (mut min_u, mut max_u) = (f32::MAX, f32::MIN);
                let (mut min_v, mut max_v) = (f32::MAX, f32::MIN);
                for uv in &self.uvs {
                    min_u = min_u.min(uv.x); max_u = max_u.max(uv.x);
                    min_v = min_v.min(uv.y); max_v = max_v.max(uv.y);
                }
                let du = 0.5 - (min_u + max_u) * 0.5;
                let dv = 0.5 - (min_v + max_v) * 0.5;
                for (i, uv) in self.uvs.iter_mut().enumerate() {
                    if !self.pinned_uvs.get(i).copied().unwrap_or(false) {
                        uv.x += du;
                        uv.y += dv;
                    }
                }
            }
        }
    }

    pub fn uv_transform(&mut self, du: f32, dv: f32, rot_deg: f32, scale: f32) {
        self.ensure_attributes();
        let rad = rot_deg.to_radians();
        let (s, c) = (rad.sin(), rad.cos());
        let sc = scale.clamp(0.1, 10.0);
        for (i, uv) in self.uvs.iter_mut().enumerate() {
            if self.pinned_uvs.get(i).copied().unwrap_or(false) { continue; }
            let x = (uv.x - 0.5) * sc;
            let y = (uv.y - 0.5) * sc;
            let rx = x * c - y * s;
            let ry = x * s + y * c;
            uv.x = rx + 0.5 + du;
            uv.y = ry + 0.5 + dv;
        }
    }

    pub fn uv_flip(&mut self, flip_u: bool, flip_v: bool) {
        self.ensure_attributes();
        for (i, uv) in self.uvs.iter_mut().enumerate() {
            if self.pinned_uvs.get(i).copied().unwrap_or(false) { continue; }
            if flip_u { uv.x = 1.0 - uv.x; }
            if flip_v { uv.y = 1.0 - uv.y; }
        }
    }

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
        for (i, uv) in self.uvs.iter_mut().enumerate() {
            if self.pinned_uvs.get(i).copied().unwrap_or(false) { continue; }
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
            pinned_uvs: self.pinned_uvs.clone(),
            uv_seams: self.uv_seams.clone(),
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
