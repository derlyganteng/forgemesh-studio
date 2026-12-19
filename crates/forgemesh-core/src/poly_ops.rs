//! Blender-grade polygon modeling operations:
//! Transform, Extrude, Inset, Bevel, Catmull-Clark Subdivision, Solidify, Loop Cut,
//! Poke Faces, Triangulate, Simple Deforms (Twist/Taper/Bend), Smooth, Mirror, Merge, Flip Normals.

use crate::math::{Color, Mat4, Vec3};
use crate::mesh::Mesh;
use std::collections::{HashMap, HashSet};

pub fn translate(mesh: &mut Mesh, delta: Vec3) {
    for v in &mut mesh.vertices { *v += delta; }
}

pub fn scale(mesh: &mut Mesh, factor: Vec3) {
    for v in &mut mesh.vertices { *v = *v * factor; }
}

pub fn rotate_euler_deg(mesh: &mut Mesh, deg: Vec3) {
    let m = Mat4::from_euler_deg(deg);
    for v in &mut mesh.vertices { *v = m.transform_point(*v); }
}

pub fn drop_to_floor(mesh: &mut Mesh) {
    let b = mesh.bounds();
    if b.is_valid() { translate(mesh, Vec3::new(0.0, -b.min.y, 0.0)); }
}

pub fn center_origin(mesh: &mut Mesh) {
    let b = mesh.bounds();
    if b.is_valid() { translate(mesh, -b.center()); }
}

/// Extrudes selected faces along their outward normals by `distance`.
pub fn extrude_faces(mesh: &mut Mesh, face_indices: &[usize], distance: f32) {
    mesh.ensure_attributes();
    let mut new_faces = Vec::new();
    for &fi in face_indices {
        if fi >= mesh.faces.len() { continue; }
        let n = mesh.face_normal(fi);
        let old_face = mesh.faces[fi].clone();
        let k = old_face.len();
        if k < 3 { continue; }

        let mut top_ring = Vec::with_capacity(k);
        for &vi in &old_face {
            let new_idx = mesh.vertices.len();
            mesh.vertices.push(mesh.vertices[vi] + n * distance);
            mesh.uvs.push(mesh.uvs[vi]);
            mesh.colors.push(mesh.colors[vi]);
            mesh.skin.push(mesh.skin[vi]);
            top_ring.push(new_idx);
        }
        mesh.faces[fi] = top_ring.clone();
        for i in 0..k {
            let next = (i + 1) % k;
            new_faces.push(vec![old_face[i], old_face[next], top_ring[next], top_ring[i]]);
        }
    }
    mesh.faces.extend(new_faces);
}

/// Insets selected faces toward their centroid by `ratio` (0.02..0.92).
pub fn inset_faces(mesh: &mut Mesh, face_indices: &[usize], ratio: f32) {
    mesh.ensure_attributes();
    let t = ratio.clamp(0.02, 0.92);
    let mut new_faces = Vec::new();
    for &fi in face_indices {
        if fi >= mesh.faces.len() { continue; }
        let center = mesh.face_center(fi);
        let old_face = mesh.faces[fi].clone();
        let k = old_face.len();
        if k < 3 { continue; }

        let mut inner_ring = Vec::with_capacity(k);
        for &vi in &old_face {
            let new_idx = mesh.vertices.len();
            mesh.vertices.push(mesh.vertices[vi].lerp(center, t));
            mesh.uvs.push(mesh.uvs[vi]);
            mesh.colors.push(mesh.colors[vi]);
            mesh.skin.push(mesh.skin[vi]);
            inner_ring.push(new_idx);
        }
        mesh.faces[fi] = inner_ring.clone();
        for i in 0..k {
            let next = (i + 1) % k;
            new_faces.push(vec![old_face[i], old_face[next], inner_ring[next], inner_ring[i]]);
        }
    }
    mesh.faces.extend(new_faces);
}

/// Hard-surface bevel on selected faces.
pub fn bevel_faces(mesh: &mut Mesh, face_indices: &[usize], amount: f32) {
    let inset_t = amount.clamp(0.05, 0.45);
    inset_faces(mesh, face_indices, inset_t);
    extrude_faces(mesh, face_indices, inset_t * 0.35);
}

/// Blender Loop Cut (Ctrl+R): splits every quad/polygon by inserting midpoints on vertical/spanning edges.
pub fn loop_cut_subdivide_edges(mesh: &Mesh) -> Mesh {
    let mut new_verts = mesh.vertices.clone();
    let mut mid_cache: HashMap<(usize, usize), usize> = HashMap::new();
    let mut get_mid = |a: usize, b: usize, verts: &mut Vec<Vec3>| -> usize {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(&idx) = mid_cache.get(&key) { return idx; }
        let idx = verts.len();
        verts.push((verts[a] + verts[b]) * 0.5);
        mid_cache.insert(key, idx);
        idx
    };

    let mut new_faces = Vec::new();
    for face in &mesh.faces {
        if face.len() == 4 {
            let (v0, v1, v2, v3) = (face[0], face[1], face[2], face[3]);
            let m01 = get_mid(v0, v1, &mut new_verts);
            let m12 = get_mid(v1, v2, &mut new_verts);
            let m23 = get_mid(v2, v3, &mut new_verts);
            let m30 = get_mid(v3, v0, &mut new_verts);
            let center = new_verts.len();
            new_verts.push((new_verts[v0] + new_verts[v1] + new_verts[v2] + new_verts[v3]) * 0.25);
            new_faces.push(vec![v0, m01, center, m30]);
            new_faces.push(vec![m01, v1, m12, center]);
            new_faces.push(vec![center, m12, v2, m23]);
            new_faces.push(vec![m30, center, m23, v3]);
        } else if face.len() == 3 {
            let (v0, v1, v2) = (face[0], face[1], face[2]);
            let m01 = get_mid(v0, v1, &mut new_verts);
            let m12 = get_mid(v1, v2, &mut new_verts);
            let m20 = get_mid(v2, v0, &mut new_verts);
            new_faces.push(vec![v0, m01, m20]);
            new_faces.push(vec![m01, v1, m12]);
            new_faces.push(vec![m20, m12, v2]);
            new_faces.push(vec![m01, m12, m20]);
        } else if face.len() > 4 {
            let c_idx = new_verts.len();
            let mut sum = Vec3::ZERO;
            for &vi in face { sum += new_verts[vi]; }
            new_verts.push(sum / face.len() as f32);
            for i in 0..face.len() {
                new_faces.push(vec![face[i], face[(i + 1) % face.len()], c_idx]);
            }
        }
    }
    Mesh::new(new_verts, new_faces)
}

/// Blender Solidify Modifier: offsets a reversed inner shell along vertex normals and stitches boundary edges.
pub fn solidify(mesh: &Mesh, thickness: f32) -> Mesh {
    let normals = mesh.compute_vertex_normals();
    let n = mesh.vertices.len();
    let mut verts = mesh.vertices.clone();
    for i in 0..n {
        verts.push(mesh.vertices[i] - normals[i] * thickness);
    }
    let mut faces = mesh.faces.clone();
    // Inner shell with flipped winding
    for face in &mesh.faces {
        let mut inner: Vec<usize> = face.iter().map(|&vi| vi + n).collect();
        inner.reverse();
        faces.push(inner);
    }
    // Stitch open boundary edges (edges used by only 1 face)
    let mut edge_counts: HashMap<(usize, usize), usize> = HashMap::new();
    for face in &mesh.faces {
        for i in 0..face.len() {
            let a = face[i];
            let b = face[(i + 1) % face.len()];
            let key = if a < b { (a, b) } else { (b, a) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }
    for face in &mesh.faces {
        for i in 0..face.len() {
            let a = face[i];
            let b = face[(i + 1) % face.len()];
            let key = if a < b { (a, b) } else { (b, a) };
            if edge_counts.get(&key) == Some(&1) {
                faces.push(vec![b, a, a + n, b + n]);
            }
        }
    }
    Mesh::new(verts, faces)
}

/// Blender Poke Faces: inserts a center vertex per face (slightly pushed out) and fans triangles.
pub fn poke_faces(mesh: &mut Mesh, offset: f32) {
    mesh.ensure_attributes();
    let old_faces = mesh.faces.clone();
    let mut new_faces = Vec::new();
    for (fi, face) in old_faces.iter().enumerate() {
        if face.len() < 3 { continue; }
        let c = mesh.face_center(fi) + mesh.face_normal(fi) * offset;
        let ci = mesh.vertices.len();
        mesh.vertices.push(c);
        mesh.uvs.push(mesh.uvs[face[0]]);
        mesh.colors.push(mesh.colors[face[0]]);
        mesh.skin.push(mesh.skin[face[0]]);
        for i in 0..face.len() {
            new_faces.push(vec![face[i], face[(i + 1) % face.len()], ci]);
        }
    }
    mesh.faces = new_faces;
}

/// Blender Triangulate (Ctrl+T): converts all quads and n-gons into triangles.
pub fn triangulate_mesh(mesh: &mut Mesh) {
    let tris = mesh.triangulate();
    mesh.faces = tris.into_iter().map(|t| vec![t[0], t[1], t[2]]).collect();
}

/// Blender Simple Deform: Twist around Y axis by `angle_deg`.
pub fn deform_twist(mesh: &mut Mesh, angle_deg: f32) {
    let b = mesh.bounds();
    let h = b.size().y.max(1e-4);
    for v in &mut mesh.vertices {
        let t = (v.y - b.min.y) / h - 0.5;
        let rad = (t * angle_deg).to_radians();
        let (s, c) = rad.sin_cos();
        let nx = v.x * c - v.z * s;
        let nz = v.x * s + v.z * c;
        v.x = nx;
        v.z = nz;
    }
}

/// Blender Simple Deform: Taper XZ along Y height.
pub fn deform_taper(mesh: &mut Mesh, factor: f32) {
    let b = mesh.bounds();
    let h = b.size().y.max(1e-4);
    for v in &mut mesh.vertices {
        let t = (v.y - b.min.y) / h;
        let scale_xz = (1.0 + factor * (t - 0.5)).max(0.12);
        v.x *= scale_xz;
        v.z *= scale_xz;
    }
}

/// Blender Simple Deform: Bend along Y toward +X.
pub fn deform_bend(mesh: &mut Mesh, angle_deg: f32) {
    let b = mesh.bounds();
    let h = b.size().y.max(1e-4);
    for v in &mut mesh.vertices {
        let t = (v.y - b.min.y) / h;
        let rad = (t * angle_deg).to_radians();
        let (s, c) = rad.sin_cos();
        let ny = (v.y - b.min.y) * c;
        let nx = v.x + (v.y - b.min.y) * s * 0.5;
        v.x = nx;
        v.y = b.min.y + ny;
    }
}

/// Blender Flip Normals (Alt+N -> Flip).
pub fn flip_normals(mesh: &mut Mesh) {
    for f in &mut mesh.faces {
        f.reverse();
    }
}

/// Genuine Catmull-Clark Subdivision Surface.
pub fn subdivide_catmull_clark(mesh: &Mesh, levels: usize) -> Mesh {
    let mut current = mesh.clone();
    for _ in 0..levels.min(3) {
        current = catmull_clark_once(&current);
    }
    current.generate_box_uvs();
    current
}

fn catmull_clark_once(mesh: &Mesh) -> Mesh {
    let num_v = mesh.vertices.len();
    let num_f = mesh.faces.len();
    if num_v == 0 || num_f == 0 { return mesh.clone(); }

    let face_points: Vec<Vec3> = (0..num_f).map(|fi| mesh.face_center(fi)).collect();
    let mut edge_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); num_v];
    let mut vert_edges: Vec<HashSet<(usize, usize)>> = vec![HashSet::new(); num_v];

    for (fi, face) in mesh.faces.iter().enumerate() {
        let k = face.len();
        for i in 0..k {
            let a = face[i];
            let b = face[(i + 1) % k];
            let key = if a < b { (a, b) } else { (b, a) };
            edge_faces.entry(key).or_default().push(fi);
            vert_faces[a].push(fi);
            vert_edges[a].insert(key);
            vert_edges[b].insert(key);
        }
    }

    let mut new_verts = vec![Vec3::ZERO; num_v];
    let face_point_offset = new_verts.len();
    new_verts.extend_from_slice(&face_points);

    let mut edge_point_idx: HashMap<(usize, usize), usize> = HashMap::new();
    for (&(a, b), adj) in &edge_faces {
        let mid = (mesh.vertices[a] + mesh.vertices[b]) * 0.5;
        let ep = if adj.len() == 2 {
            (mesh.vertices[a] + mesh.vertices[b] + face_points[adj[0]] + face_points[adj[1]]) * 0.25
        } else {
            mid
        };
        let idx = new_verts.len();
        new_verts.push(ep);
        edge_point_idx.insert((a, b), idx);
    }

    for vi in 0..num_v {
        let p = mesh.vertices[vi];
        let adj_f = &vert_faces[vi];
        let adj_e = &vert_edges[vi];
        if adj_f.is_empty() || adj_e.is_empty() {
            new_verts[vi] = p;
            continue;
        }
        let n = adj_f.len() as f32;
        let mut f_avg = Vec3::ZERO;
        for &fi in adj_f { f_avg += face_points[fi]; }
        f_avg = f_avg / n;

        let mut r_avg = Vec3::ZERO;
        for &(a, b) in adj_e { r_avg += (mesh.vertices[a] + mesh.vertices[b]) * 0.5; }
        r_avg = r_avg / (adj_e.len() as f32);

        if adj_e.len() != adj_f.len() {
            new_verts[vi] = (p + r_avg) * 0.5;
        } else {
            new_verts[vi] = (f_avg + r_avg * 2.0 + p * (n - 3.0)) / n;
        }
    }

    let mut new_faces = Vec::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        let k = face.len();
        let fp = face_point_offset + fi;
        for i in 0..k {
            let v = face[i];
            let prev = face[(i + k - 1) % k];
            let next = face[(i + 1) % k];
            let e_prev = edge_point_idx[&if prev < v { (prev, v) } else { (v, prev) }];
            let e_next = edge_point_idx[&if v < next { (v, next) } else { (next, v) }];
            new_faces.push(vec![v, e_next, fp, e_prev]);
        }
    }
    Mesh::new(new_verts, new_faces)
}

pub fn laplacian_smooth(mesh: &mut Mesh, iterations: usize, factor: f32) {
    let lambda = factor.clamp(0.05, 0.9);
    let n = mesh.vertices.len();
    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, b) in mesh.unique_edges() {
        neighbors[a].push(b);
        neighbors[b].push(a);
    }
    for _ in 0..iterations.min(20) {
        let old = mesh.vertices.clone();
        for i in 0..n {
            if neighbors[i].is_empty() { continue; }
            let mut avg = Vec3::ZERO;
            for &nb in &neighbors[i] { avg += old[nb]; }
            avg = avg / (neighbors[i].len() as f32);
            mesh.vertices[i] = old[i].lerp(avg, lambda);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis { X, Y, Z }

pub fn mirror_merge(mesh: &Mesh, axis: Axis) -> Mesh {
    let mut mirrored = mesh.clone();
    for v in &mut mirrored.vertices {
        match axis {
            Axis::X => v.x = -v.x,
            Axis::Y => v.y = -v.y,
            Axis::Z => v.z = -v.z,
        }
    }
    for f in &mut mirrored.faces { f.reverse(); }
    merge(mesh, &mirrored)
}

pub fn merge(a: &Mesh, b: &Mesh) -> Mesh {
    let mut out = a.clone();
    out.ensure_attributes();
    let mut b_copy = b.clone();
    b_copy.ensure_attributes();
    let offset = out.vertices.len();
    out.vertices.extend_from_slice(&b_copy.vertices);
    out.uvs.extend_from_slice(&b_copy.uvs);
    out.colors.extend_from_slice(&b_copy.colors);
    out.skin.extend_from_slice(&b_copy.skin);
    for face in &b_copy.faces {
        out.faces.push(face.iter().map(|&idx| idx + offset).collect());
    }
    out
}

pub fn delete_faces(mesh: &mut Mesh, face_indices: &[usize]) {
    let to_del: HashSet<usize> = face_indices.iter().copied().collect();
    mesh.faces = mesh.faces.iter().enumerate()
        .filter(|(i, _)| !to_del.contains(i))
        .map(|(_, f)| f.clone())
        .collect();
}


// ========================== RETOPOLOGY ENGINE (v2.7.0) ==========================

/// Spatial Vertex-Clustering Decimation: reduces polygon count cleanly while preserving silhouette & UVs.
pub fn retopo_decimate(mesh: &Mesh, target_ratio: f32) -> Mesh {
    if mesh.vertices.len() < 12 || mesh.faces.len() < 8 {
        return mesh.clone();
    }
    let ratio = target_ratio.clamp(0.15, 0.85);
    let b = mesh.bounds();
    let sz = b.size();
    let max_dim = sz.x.max(sz.y).max(sz.z).max(1e-4);
    let target_verts = ((mesh.vertices.len() as f32) * ratio).max(8.0);
    // Estimate grid divisions along max axis
    let divs = (target_verts.sqrt() * 0.92).clamp(3.0, 64.0);
    let cell = (max_dim / divs).max(1e-4);

    let mut cell_map: HashMap<(i32, i32, i32), usize> = HashMap::new();
    let mut sum_pos: Vec<Vec3> = Vec::new();
    let mut sum_uv: Vec<crate::math::Vec2> = Vec::new();
    let mut sum_col: Vec<Color> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut remap: Vec<usize> = vec![0; mesh.vertices.len()];

    for (vi, &v) in mesh.vertices.iter().enumerate() {
        let key = (
            ((v.x - b.min.x) / cell).floor() as i32,
            ((v.y - b.min.y) / cell).floor() as i32,
            ((v.z - b.min.z) / cell).floor() as i32,
        );
        let uv = mesh.uvs.get(vi).copied().unwrap_or(crate::math::Vec2::ZERO);
        let col = mesh.colors.get(vi).copied().unwrap_or(Color::WHITE);
        let new_idx = if let Some(&idx) = cell_map.get(&key) {
            sum_pos[idx] += v;
            sum_uv[idx] = crate::math::Vec2::new(sum_uv[idx].x + uv.x, sum_uv[idx].y + uv.y);
            sum_col[idx] = Color::rgb(sum_col[idx].r + col.r, sum_col[idx].g + col.g, sum_col[idx].b + col.b);
            counts[idx] += 1;
            idx
        } else {
            let idx = sum_pos.len();
            cell_map.insert(key, idx);
            sum_pos.push(v);
            sum_uv.push(uv);
            sum_col.push(col);
            counts.push(1);
            idx
        };
        remap[vi] = new_idx;
    }

    let verts: Vec<Vec3> = sum_pos.iter().enumerate().map(|(i, &p)| p * (1.0 / counts[i] as f32)).collect();
    let uvs: Vec<crate::math::Vec2> = sum_uv.iter().enumerate().map(|(i, &u)| crate::math::Vec2::new(u.x / counts[i] as f32, u.y / counts[i] as f32)).collect();
    let colors: Vec<Color> = sum_col.iter().enumerate().map(|(i, &c)| Color::rgb(c.r / counts[i] as f32, c.g / counts[i] as f32, c.b / counts[i] as f32)).collect();

    let mut new_faces: Vec<Vec<usize>> = Vec::new();
    let mut seen_faces: std::collections::HashSet<Vec<usize>> = std::collections::HashSet::new();
    for face in &mesh.faces {
        let mut nf: Vec<usize> = Vec::with_capacity(face.len());
        for &vi in face {
            let nv = remap[vi];
            if nf.last().copied() != Some(nv) && !nf.contains(&nv) {
                nf.push(nv);
            }
        }
        if nf.len() >= 3 {
            let mut key = nf.clone();
            key.sort_unstable();
            if seen_faces.insert(key) {
                new_faces.push(nf);
            }
        }
    }

    if new_faces.len() < 4 {
        return mesh.clone();
    }
    let mut out = Mesh::new(verts, new_faces);
    out.uvs = uvs;
    out.colors = colors;
    out.ensure_attributes();
    out
}

/// Blender-style Alt+J Tris-to-Quads: pairs coplanar adjacent triangles into clean quads.
pub fn retopo_tris_to_quads(mesh: &Mesh) -> Mesh {
    let mut edge_to_tris: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.len() == 3 {
            for k in 0..3 {
                let a = f[k];
                let b = f[(k + 1) % 3];
                let key = if a < b { (a, b) } else { (b, a) };
                edge_to_tris.entry(key).or_default().push(fi);
            }
        }
    }

    let mut used = vec![false; mesh.faces.len()];
    let mut new_faces: Vec<Vec<usize>> = Vec::new();

    for ((ea, eb), tris) in edge_to_tris {
        if tris.len() != 2 { continue; }
        let (f0, f1) = (tris[0], tris[1]);
        if used[f0] || used[f1] { continue; }
        let n0 = mesh.face_normal(f0);
        let n1 = mesh.face_normal(f1);
        if n0.dot(n1) < 0.80 { continue; } // within ~36 deg coplanar

        let t0 = &mesh.faces[f0];
        let t1 = &mesh.faces[f1];
        let opp0 = t0.iter().copied().find(|&v| v != ea && v != eb);
        let opp1 = t1.iter().copied().find(|&v| v != ea && v != eb);
        if let (Some(o0), Some(o1)) = (opp0, opp1) {
            if o0 == o1 { continue; }
            // Preserve winding of t0
            let i0 = t0.iter().position(|&v| v == o0).unwrap();
            let v_next = t0[(i0 + 1) % 3];
            let v_prev = t0[(i0 + 2) % 3];
            new_faces.push(vec![o0, v_next, o1, v_prev]);
            used[f0] = true;
            used[f1] = true;
        }
    }

    for (fi, f) in mesh.faces.iter().enumerate() {
        if !used[fi] {
            new_faces.push(f.clone());
        }
    }

    let mut out = mesh.clone();
    out.faces = new_faces;
    out
}

/// Volume-preserving Taubin Relax: evens out edge flow & quad regularity without shrinking silhouette.
pub fn retopo_relax(mesh: &Mesh, iterations: usize) -> Mesh {
    let mut out = mesh.clone();
    let n = out.vertices.len();
    if n == 0 { return out; }
    let mut neighbors = vec![Vec::new(); n];
    for (a, b) in out.unique_edges() {
        neighbors[a].push(b);
        neighbors[b].push(a);
    }
    let steps = iterations.clamp(1, 10);
    for _ in 0..steps {
        // Positive Laplacian pass (+0.33)
        let prev = out.vertices.clone();
        for i in 0..n {
            if neighbors[i].is_empty() { continue; }
            let mut avg = Vec3::ZERO;
            for &ni in &neighbors[i] { avg += prev[ni]; }
            avg = avg * (1.0 / neighbors[i].len() as f32);
            out.vertices[i] = prev[i] + (avg - prev[i]) * 0.33;
        }
        // Negative inflate pass (-0.34) to preserve volume
        let prev2 = out.vertices.clone();
        for i in 0..n {
            if neighbors[i].is_empty() { continue; }
            let mut avg = Vec3::ZERO;
            for &ni in &neighbors[i] { avg += prev2[ni]; }
            avg = avg * (1.0 / neighbors[i].len() as f32);
            out.vertices[i] = prev2[i] + (avg - prev2[i]) * (-0.34);
        }
    }
    out
}

/// Uniform Quad Remesh: Catmull-Clark quadification + Taubin flow relaxation.
pub fn retopo_quad_remesh(mesh: &Mesh) -> Mesh {
    let sub = subdivide_catmull_clark(mesh, 1);
    retopo_relax(&sub, 2)
}

/// Merge by Distance (Weld Doubles): welds near-coincident vertices within `eps`.
pub fn retopo_merge_by_distance(mesh: &Mesh, eps: f32) -> Mesh {
    let e = eps.max(1e-5);
    let mut cell_map: HashMap<(i32, i32, i32), usize> = HashMap::new();
    let mut verts: Vec<Vec3> = Vec::new();
    let mut uvs: Vec<crate::math::Vec2> = Vec::new();
    let mut colors: Vec<Color> = Vec::new();
    let mut remap = vec![0usize; mesh.vertices.len()];

    for (vi, &v) in mesh.vertices.iter().enumerate() {
        let key = ((v.x / e).round() as i32, (v.y / e).round() as i32, (v.z / e).round() as i32);
        let idx = *cell_map.entry(key).or_insert_with(|| {
            let id = verts.len();
            verts.push(v);
            uvs.push(mesh.uvs.get(vi).copied().unwrap_or(crate::math::Vec2::ZERO));
            colors.push(mesh.colors.get(vi).copied().unwrap_or(Color::WHITE));
            id
        });
        remap[vi] = idx;
    }

    let mut new_faces: Vec<Vec<usize>> = Vec::new();
    for f in &mesh.faces {
        let mut nf = Vec::with_capacity(f.len());
        for &vi in f {
            let nv = remap[vi];
            if nf.last().copied() != Some(nv) && !nf.contains(&nv) {
                nf.push(nv);
            }
        }
        if nf.len() >= 3 {
            new_faces.push(nf);
        }
    }

    let mut out = Mesh::new(verts, new_faces);
    out.uvs = uvs;
    out.colors = colors;
    out.ensure_attributes();
    out
}

/// Topological 3D Knife Cut: slices every face crossed by one or more user-drawn
/// 3D polylines `(points_local, view_dir_local)` using Sutherland-Hodgman polygon
/// splitting with shared edge-split vertices and 1-pass T-junction healing.
pub fn knife_cut_mesh(mesh: &Mesh, strokes: &[(Vec<Vec3>, Vec3)], cut_through: bool) -> Mesh {
    if strokes.is_empty() || mesh.faces.is_empty() {
        return mesh.clone();
    }
    let mut cur = mesh.clone();
    if cur.uvs.len() < cur.vertices.len() {
        cur.uvs.resize(cur.vertices.len(), crate::math::Vec2::ZERO);
    }
    if cur.colors.len() < cur.vertices.len() {
        cur.colors.resize(cur.vertices.len(), Color::WHITE);
    }

    for (pts, raw_view_dir) in strokes {
        if pts.len() < 2 { continue; }

        // Special Case: Closed Custom Shape Loop strictly inside a single face (Blender Knife custom shape cut)
        if !cut_through && pts.len() >= 4 && (pts[0] - pts[pts.len() - 1]).length() < 0.10 {
            let mut loop_pts: Vec<Vec3> = pts[..pts.len() - 1].to_vec();
            if loop_pts.len() >= 3 {
                let mut host_fi: Option<usize> = None;
                let mut host_normal = Vec3::Y;
                let mut host_origin = Vec3::ZERO;

                'find_face: for (fi, face) in cur.faces.iter().enumerate() {
                    if face.len() < 3 { continue; }
                    let p0 = cur.vertices[face[0]];
                    let p1 = cur.vertices[face[1]];
                    let p2 = cur.vertices[face[2]];
                    let fn_raw = (p1 - p0).cross(p2 - p0);
                    if fn_raw.length() < 1e-6 { continue; }
                    let fn_n = fn_raw.normalize();

                    // Check all loop points are coplanar with this face
                    if !loop_pts.iter().all(|&lp| (lp - p0).dot(fn_n).abs() < 0.09) {
                        continue;
                    }
                    // Build 2D tangent frame on face
                    let u_ax = (p1 - p0).normalize();
                    let v_ax = fn_n.cross(u_ax).normalize();
                    let poly2d: Vec<(f32, f32)> = face.iter().map(|&vi| {
                        let d = cur.vertices[vi] - p0;
                        (d.dot(u_ax), d.dot(v_ax))
                    }).collect();

                    // Point-in-polygon check for every loop point (strictly inside face)
                    let mut all_inside = true;
                    for &lp in &loop_pts {
                        let d = lp - p0;
                        let px = d.dot(u_ax);
                        let py = d.dot(v_ax);
                        let mut inside = false;
                        let n = poly2d.len();
                        for i in 0..n {
                            let (x1, y1) = poly2d[i];
                            let (x2, y2) = poly2d[(i + 1) % n];
                            if ((y1 > py) != (y2 > py))
                                && (px < (x2 - x1) * (py - y1) / ((y2 - y1) + 1e-12) + x1)
                            {
                                inside = !inside;
                            }
                        }
                        if !inside { all_inside = false; break; }
                    }
                    if all_inside {
                        host_fi = Some(fi);
                        host_normal = fn_n;
                        host_origin = p0;
                        break 'find_face;
                    }
                }

                if let Some(fi) = host_fi {
                    // Project loop_pts exactly onto face plane
                    for lp in &mut loop_pts {
                        let dist = (*lp - host_origin).dot(host_normal);
                        *lp = *lp - host_normal * dist;
                    }
                    // Ensure loop winding matches host_normal
                    let mut l_center = Vec3::ZERO;
                    for &lp in &loop_pts { l_center += lp; }
                    l_center = l_center * (1.0 / loop_pts.len() as f32);
                    let mut signed_area_n = Vec3::ZERO;
                    for i in 0..loop_pts.len() {
                        let a = loop_pts[i] - l_center;
                        let b = loop_pts[(i + 1) % loop_pts.len()] - l_center;
                        signed_area_n += a.cross(b);
                    }
                    if signed_area_n.dot(host_normal) < 0.0 {
                        loop_pts.reverse();
                    }

                    // Average UV and color from host face
                    let outer = cur.faces[fi].clone();
                    let mut avg_uv = crate::math::Vec2::ZERO;
                    let mut avg_r = 0.0f32;
                    let mut avg_g = 0.0f32;
                    let mut avg_b = 0.0f32;
                    for &vi in &outer {
                        let uv = cur.uvs.get(vi).copied().unwrap_or(crate::math::Vec2::ZERO);
                        avg_uv.x += uv.x; avg_uv.y += uv.y;
                        let c = cur.colors.get(vi).copied().unwrap_or(Color::WHITE);
                        avg_r += c.r; avg_g += c.g; avg_b += c.b;
                    }
                    let inv_m = 1.0 / outer.len() as f32;
                    avg_uv = crate::math::Vec2::new(avg_uv.x * inv_m, avg_uv.y * inv_m);
                    let avg_col = Color::rgb(avg_r * inv_m, avg_g * inv_m, avg_b * inv_m);

                    let mut inner_ids: Vec<usize> = Vec::with_capacity(loop_pts.len());
                    for &lp in &loop_pts {
                        let idx = cur.vertices.len();
                        cur.vertices.push(lp);
                        cur.uvs.push(avg_uv);
                        cur.colors.push(avg_col);
                        inner_ids.push(idx);
                    }

                    // Build clean collar triangles sealing outer ring <-> inner custom shape ring
                    let u_ax = (cur.vertices[outer[1]] - cur.vertices[outer[0]]).normalize();
                    let v_ax = host_normal.cross(u_ax).normalize();
                    let angle_of = |vi: usize| -> f32 {
                        let d = cur.vertices[vi] - l_center;
                        d.dot(v_ax).atan2(d.dot(u_ax))
                    };
                    // Align both rings starting at closest angular match
                    let mut best_o = 0usize;
                    let mut best_i = 0usize;
                    let mut best_d = f32::MAX;
                    for (oi, &ov) in outer.iter().enumerate() {
                        for (ii, &iv) in inner_ids.iter().enumerate() {
                            let d = (cur.vertices[ov] - cur.vertices[iv]).length();
                            if d < best_d { best_d = d; best_o = oi; best_i = ii; }
                        }
                    }
                    let m = outer.len();
                    let k = inner_ids.len();
                    let o_ring: Vec<usize> = (0..m).map(|s| outer[(best_o + s) % m]).collect();
                    let i_ring: Vec<usize> = (0..k).map(|s| inner_ids[(best_i + s) % k]).collect();

                    let mut collar_faces: Vec<Vec<usize>> = Vec::with_capacity(m + k + 1);
                    // Inner custom shape face itself
                    collar_faces.push(inner_ids.clone());

                    let mut oi = 0usize;
                    let mut ii = 0usize;
                    let _ = angle_of(o_ring[0]);
                    while oi < m || ii < k {
                        let o_cur = o_ring[oi % m];
                        let o_nxt = o_ring[(oi + 1) % m];
                        let i_cur = i_ring[ii % k];
                        let i_nxt = i_ring[(ii + 1) % k];
                        let advance_outer = if oi >= m {
                            false
                        } else if ii >= k {
                            true
                        } else {
                            let d_o = (cur.vertices[o_nxt] - cur.vertices[i_cur]).length();
                            let d_i = (cur.vertices[o_cur] - cur.vertices[i_nxt]).length();
                            d_o <= d_i
                        };
                        if advance_outer {
                            collar_faces.push(vec![o_cur, o_nxt, i_cur]);
                            oi += 1;
                        } else {
                            collar_faces.push(vec![o_cur, i_nxt, i_cur]);
                            ii += 1;
                        }
                    }

                    cur.faces.swap_remove(fi);
                    cur.faces.extend(collar_faces);
                    continue;
                }
            }
        }
        if pts.len() < 2 { continue; }
        let view_dir = if raw_view_dir.length() > 1e-5 {
            raw_view_dir.normalize()
        } else {
            Vec3::new(0.0, 0.0, -1.0)
        };

        for win in pts.windows(2) {
            let a = win[0];
            let b = win[1];
            let seg = b - a;
            let seg_len = seg.length();
            if seg_len < 1e-4 { continue; }
            let t_dir = seg * (1.0 / seg_len);
            let plane_n_raw = seg.cross(view_dir);
            if plane_n_raw.length() < 1e-5 { continue; }
            let plane_n = plane_n_raw.normalize();

            let mut edge_splits: std::collections::HashMap<(usize, usize), usize> =
                std::collections::HashMap::new();
            let mut next_faces: Vec<Vec<usize>> = Vec::with_capacity(cur.faces.len() + 16);
            let mut split_flags: Vec<bool> = Vec::with_capacity(cur.faces.len());

            let old_faces = cur.faces.clone();
            for face in &old_faces {
                if face.len() < 3 {
                    next_faces.push(face.clone());
                    split_flags.push(false);
                    continue;
                }
                let mut dists: Vec<f32> = Vec::with_capacity(face.len());
                let mut has_pos = false;
                let mut has_neg = false;
                for &vi in face {
                    let d = (cur.vertices[vi] - a).dot(plane_n);
                    if d > 1e-5 { has_pos = true; }
                    if d < -1e-5 { has_neg = true; }
                    dists.push(d);
                }
                if !(has_pos && has_neg) {
                    next_faces.push(face.clone());
                    split_flags.push(false);
                    continue;
                }

                // Compute face normal to avoid accidentally slicing back-facing geometry far from stroke
                let p0 = cur.vertices[face[0]];
                let p1 = cur.vertices[face[1]];
                let p2 = cur.vertices[face[2]];
                let face_n = (p1 - p0).cross(p2 - p0).normalize();
                let front_facing = face_n.dot(-view_dir) > -0.25;

                // Check if at least one edge intersection lies along this stroke segment span
                let mut in_span = false;
                let margin = (seg_len * 0.25).clamp(0.06, 0.28);
                for i in 0..face.len() {
                    let j = (i + 1) % face.len();
                    let di = dists[i];
                    let dj = dists[j];
                    if (di > 1e-5 && dj < -1e-5) || (di < -1e-5 && dj > 1e-5) {
                        let alpha = di / (di - dj);
                        let p_hit = cur.vertices[face[i]]
                            + (cur.vertices[face[j]] - cur.vertices[face[i]]) * alpha;
                        let proj = (p_hit - a).dot(t_dir);
                        if proj >= -margin && proj <= seg_len + margin {
                            let closest = a + t_dir * proj.clamp(0.0, seg_len);
                            let dist_to_seg = (p_hit - closest).length();
                            if cut_through || (front_facing && dist_to_seg < 0.65) {
                                in_span = true;
                                break;
                            }
                        }
                    }
                }

                if !in_span {
                    next_faces.push(face.clone());
                    split_flags.push(false);
                    continue;
                }

                // Split polygon cleanly into pos_poly and neg_poly, sharing edge split vertices
                let mut pos_poly: Vec<usize> = Vec::new();
                let mut neg_poly: Vec<usize> = Vec::new();
                for i in 0..face.len() {
                    let j = (i + 1) % face.len();
                    let vi = face[i];
                    let vj = face[j];
                    let di = dists[i];
                    let dj = dists[j];

                    if di >= -1e-5 { pos_poly.push(vi); }
                    if di <= 1e-5 { neg_poly.push(vi); }

                    if (di > 1e-5 && dj < -1e-5) || (di < -1e-5 && dj > 1e-5) {
                        let key = if vi < vj { (vi, vj) } else { (vj, vi) };
                        let split_vi = *edge_splits.entry(key).or_insert_with(|| {
                            let alpha = (di / (di - dj)).clamp(0.0, 1.0);
                            let np = cur.vertices[vi] + (cur.vertices[vj] - cur.vertices[vi]) * alpha;
                            let uv_i = cur.uvs.get(vi).copied().unwrap_or(crate::math::Vec2::ZERO);
                            let uv_j = cur.uvs.get(vj).copied().unwrap_or(crate::math::Vec2::ZERO);
                            let nuv = crate::math::Vec2::new(
                                uv_i.x + (uv_j.x - uv_i.x) * alpha,
                                uv_i.y + (uv_j.y - uv_i.y) * alpha,
                            );
                            let ci = cur.colors.get(vi).copied().unwrap_or(Color::WHITE);
                            let cj = cur.colors.get(vj).copied().unwrap_or(Color::WHITE);
                            let ncol = Color::rgb(
                                ci.r + (cj.r - ci.r) * alpha,
                                ci.g + (cj.g - ci.g) * alpha,
                                ci.b + (cj.b - ci.b) * alpha,
                            );
                            let idx = cur.vertices.len();
                            cur.vertices.push(np);
                            cur.uvs.push(nuv);
                            cur.colors.push(ncol);
                            idx
                        });
                        if pos_poly.last().copied() != Some(split_vi) { pos_poly.push(split_vi); }
                        if neg_poly.last().copied() != Some(split_vi) { neg_poly.push(split_vi); }
                    }
                }
                // Deduplicate closing vertex if needed
                if pos_poly.len() >= 2 && pos_poly.first() == pos_poly.last() { pos_poly.pop(); }
                if neg_poly.len() >= 2 && neg_poly.first() == neg_poly.last() { neg_poly.pop(); }

                if pos_poly.len() >= 3 && neg_poly.len() >= 3 {
                    next_faces.push(pos_poly);
                    split_flags.push(true);
                    next_faces.push(neg_poly);
                    split_flags.push(true);
                } else {
                    next_faces.push(face.clone());
                    split_flags.push(false);
                }
            }

            // 1-pass T-junction healer for unsplit neighbor faces sharing a split edge
            if !edge_splits.is_empty() {
                for (fi, face) in next_faces.iter_mut().enumerate() {
                    if split_flags[fi] { continue; }
                    let mut healed = Vec::with_capacity(face.len() + 2);
                    for i in 0..face.len() {
                        let vi = face[i];
                        let vj = face[(i + 1) % face.len()];
                        healed.push(vi);
                        let key = if vi < vj { (vi, vj) } else { (vj, vi) };
                        if let Some(&sv) = edge_splits.get(&key) {
                            if sv != vi && sv != vj {
                                healed.push(sv);
                            }
                        }
                    }
                    *face = healed;
                }
            }

            cur.faces = next_faces;
        }
    }
    cur
}
