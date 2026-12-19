//! Parametric CAD & Blender-grade Procedural Modeling:
//! - Exact-dimension parts: Tube, Gear, Loft, Lathe (Revolve), Curve Sweep (with Catmull-Rom + Bishop frame), 2D Extrude w/ Bevel
//! - Non-destructive modifier stack
//! - SDF/voxel solid Boolean CSG (Union / Subtract / Intersect) guaranteed watertight.

use crate::math::{Aabb, Vec3};
use crate::mesh::Mesh;
use crate::poly_ops::{self, Axis};
use std::f32::consts::PI;

/// Hollow cylindrical tube / pipe with exact inner & outer radii and height.
pub fn parametric_tube(outer_r: f32, inner_r: f32, height: f32, segments: usize) -> Mesh {
    let segs = segments.max(6);
    let r_out = outer_r.max(0.05);
    let r_in = inner_r.clamp(0.01, r_out - 0.01);
    let h = height * 0.5;
    let mut verts = Vec::with_capacity(segs * 4);

    for s in 0..segs {
        let th = 2.0 * PI * (s as f32) / (segs as f32);
        let (st, ct) = th.sin_cos();
        verts.push(Vec3::new(r_out * ct, -h, r_out * st)); // 0: outer bottom
        verts.push(Vec3::new(r_out * ct,  h, r_out * st)); // 1: outer top
        verts.push(Vec3::new(r_in  * ct,  h, r_in  * st)); // 2: inner top
        verts.push(Vec3::new(r_in  * ct, -h, r_in  * st)); // 3: inner bottom
    }

    let mut faces = Vec::with_capacity(segs * 4);
    for s in 0..segs {
        let next = (s + 1) % segs;
        let a = s * 4;
        let b = next * 4;
        faces.push(vec![a, a + 1, b + 1, b]);         // outer wall
        faces.push(vec![a + 1, a + 2, b + 2, b + 1]); // top rim
        faces.push(vec![a + 2, a + 3, b + 3, b + 2]); // inner wall
        faces.push(vec![a + 3, a, b, b + 3]);         // bottom rim
    }
    Mesh::new(verts, faces)
}

/// Parametric mechanical spur gear with exact tooth count, pitch radius, tooth depth, and thickness.
pub fn parametric_gear(teeth: usize, pitch_radius: f32, tooth_depth: f32, thickness: f32) -> Mesh {
    let t = teeth.max(6);
    let steps = t * 4;
    let r_inner = (pitch_radius - tooth_depth * 0.5).max(0.1);
    let r_outer = pitch_radius + tooth_depth * 0.5;
    let h = thickness * 0.5;

    let mut verts = Vec::with_capacity(steps * 2 + 2);
    for i in 0..steps {
        let angle = 2.0 * PI * (i as f32) / (steps as f32);
        let r = match i % 4 {
            1 | 2 => r_outer,
            _ => r_inner,
        };
        let (s, c) = angle.sin_cos();
        verts.push(Vec3::new(r * c, -h, r * s));
        verts.push(Vec3::new(r * c,  h, r * s));
    }
    let bottom_center = verts.len();
    verts.push(Vec3::new(0.0, -h, 0.0));
    let top_center = verts.len();
    verts.push(Vec3::new(0.0, h, 0.0));

    let mut faces = Vec::with_capacity(steps * 3);
    for i in 0..steps {
        let next = (i + 1) % steps;
        let b0 = i * 2;
        let t0 = b0 + 1;
        let b1 = next * 2;
        let t1 = b1 + 1;
        faces.push(vec![b0, t0, t1, b1]);
        faces.push(vec![top_center, t1, t0]);
        faces.push(vec![bottom_center, b0, b1]);
    }
    Mesh::new(verts, faces)
}

/// Pure-Rust native Loft through 2+ cross-section rings of equal point count.
pub fn parametric_loft(rings: &[Vec<Vec3>], cap_bottom: bool, cap_top: bool, closed_u: bool) -> Mesh {
    if rings.len() < 2 {
        return Mesh::empty();
    }
    let ring_len = rings[0].len();
    if ring_len < 2 || rings.iter().any(|r| r.len() != ring_len) {
        return Mesh::empty();
    }
    let mut verts = Vec::with_capacity(rings.len() * ring_len + 2);
    for ring in rings {
        for &p in ring {
            verts.push(p);
        }
    }
    let mut faces = Vec::new();
    let u_edges = if closed_u { ring_len } else { ring_len - 1 };
    for r in 0..(rings.len() - 1) {
        let a_base = r * ring_len;
        let b_base = (r + 1) * ring_len;
        for i in 0..u_edges {
            let j = (i + 1) % ring_len;
            faces.push(vec![a_base + i, a_base + j, b_base + j, b_base + i]);
        }
    }
    if closed_u && ring_len >= 3 {
        if cap_bottom {
            let mut c = Vec3::ZERO;
            for &p in &rings[0] { c += p; }
            let ci = verts.len();
            verts.push(c / (ring_len as f32));
            for i in 0..ring_len {
                let j = (i + 1) % ring_len;
                faces.push(vec![ci, j, i]);
            }
        }
        if cap_top {
            let last_base = (rings.len() - 1) * ring_len;
            let mut c = Vec3::ZERO;
            for &p in &rings[rings.len() - 1] { c += p; }
            let ci = verts.len();
            verts.push(c / (ring_len as f32));
            for i in 0..ring_len {
                let j = (i + 1) % ring_len;
                faces.push(vec![ci, last_base + i, last_base + j]);
            }
        }
    }
    Mesh::new(verts, faces)
}

/// Parametric Lathe / Revolve: revolves a 2D `(radius, y)` profile around the Y axis.
/// Produces clean quad topology with automatic pole welding when `radius <= 1e-4`.
pub fn parametric_lathe(profile: &[(f32, f32)], segments: usize, arc_deg: f32, cap_ends: bool) -> Mesh {
    if profile.len() < 2 {
        return Mesh::empty();
    }
    let segs = segments.clamp(3, 128);
    let arc = arc_deg.clamp(5.0, 360.0);
    let full_circle = (arc - 360.0).abs() < 0.01;
    let ring_cols = if full_circle { segs } else { segs + 1 };
    let arc_rad = arc.to_radians();

    let mut verts = Vec::with_capacity(profile.len() * ring_cols + 2);
    // Track per-profile-row vertex indices: either a single pole index or `ring_cols` indices
    let mut rows: Vec<Vec<usize>> = Vec::with_capacity(profile.len());

    for &(r_raw, y) in profile {
        let r = r_raw.max(0.0);
        if r <= 1e-4 {
            let idx = verts.len();
            verts.push(Vec3::new(0.0, y, 0.0));
            rows.push(vec![idx]);
        } else {
            let mut row = Vec::with_capacity(ring_cols);
            for s in 0..ring_cols {
                let t = (s as f32) / (segs as f32);
                let th = t * arc_rad;
                let (st, ct) = th.sin_cos();
                let idx = verts.len();
                verts.push(Vec3::new(r * ct, y, r * st));
                row.push(idx);
            }
            rows.push(row);
        }
    }

    let mut faces = Vec::new();
    for p in 0..(rows.len() - 1) {
        let a = &rows[p];
        let b = &rows[p + 1];
        if a.len() == 1 && b.len() == 1 {
            continue;
        } else if a.len() == 1 {
            let pole = a[0];
            for s in 0..segs {
                let next = if full_circle { (s + 1) % segs } else { s + 1 };
                faces.push(vec![pole, b[next], b[s]]);
            }
        } else if b.len() == 1 {
            let pole = b[0];
            for s in 0..segs {
                let next = if full_circle { (s + 1) % segs } else { s + 1 };
                faces.push(vec![a[s], a[next], pole]);
            }
        } else {
            for s in 0..segs {
                let next = if full_circle { (s + 1) % segs } else { s + 1 };
                faces.push(vec![a[s], a[next], b[next], b[s]]);
            }
        }
    }

    if cap_ends && full_circle {
        if let Some(first) = rows.first() {
            if first.len() >= 3 {
                let y0 = profile[0].1;
                let ci = verts.len();
                verts.push(Vec3::new(0.0, y0, 0.0));
                for s in 0..segs {
                    let next = (s + 1) % segs;
                    faces.push(vec![ci, first[s], first[next]]);
                }
            }
        }
        if let Some(last) = rows.last() {
            if last.len() >= 3 {
                let y1 = profile[profile.len() - 1].1;
                let ci = verts.len();
                verts.push(Vec3::new(0.0, y1, 0.0));
                for s in 0..segs {
                    let next = (s + 1) % segs;
                    faces.push(vec![ci, last[next], last[s]]);
                }
            }
        }
    }

    Mesh::new(verts, faces)
}

/// Catmull-Rom spline interpolation for smooth curve sweeps.
fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    let a = p1 * 2.0;
    let b = (p2 - p0) * t;
    let c = (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2;
    let d = (-p0 + p1 * 3.0 - p2 * 3.0 + p3) * t3;
    (a + b + c + d) * 0.5
}

fn subdivide_path_catmull(
    path: &[Vec3],
    scales: Option<&[f32]>,
    twists: Option<&[f32]>,
    subdivs: usize,
    closed: bool,
) -> (Vec<Vec3>, Vec<f32>, Vec<f32>) {
    let n = path.len();
    let get_s = |i: usize| scales.and_then(|arr| arr.get(i).copied()).unwrap_or(1.0);
    let get_tw = |i: usize| twists.and_then(|arr| arr.get(i).copied()).unwrap_or(0.0);

    if subdivs == 0 || n < 3 {
        let s_out = (0..n).map(get_s).collect();
        let tw_out = (0..n).map(get_tw).collect();
        return (path.to_vec(), s_out, tw_out);
    }

    let steps = subdivs.clamp(1, 16);
    let seg_count = if closed { n } else { n - 1 };
    let mut out_p = Vec::with_capacity(seg_count * steps + 1);
    let mut out_s = Vec::with_capacity(seg_count * steps + 1);
    let mut out_tw = Vec::with_capacity(seg_count * steps + 1);

    let pt = |idx: isize| -> Vec3 {
        if closed {
            let m = ((idx % n as isize) + n as isize) as usize % n;
            path[m]
        } else {
            let c = idx.clamp(0, (n - 1) as isize) as usize;
            path[c]
        }
    };

    for seg in 0..seg_count {
        let i0 = seg as isize - 1;
        let i1 = seg as isize;
        let i2 = seg as isize + 1;
        let i3 = seg as isize + 2;
        let p0 = pt(i0);
        let p1 = pt(i1);
        let p2 = pt(i2);
        let p3 = pt(i3);
        let s1 = get_s(seg % n);
        let s2 = get_s((seg + 1) % n);
        let tw1 = get_tw(seg % n);
        let tw2 = get_tw((seg + 1) % n);

        for k in 0..steps {
            let t = (k as f32) / (steps as f32);
            out_p.push(catmull_rom(p0, p1, p2, p3, t));
            out_s.push(s1 + (s2 - s1) * t);
            out_tw.push(tw1 + (tw2 - tw1) * t);
        }
    }
    if !closed {
        out_p.push(path[n - 1]);
        out_s.push(get_s(n - 1));
        out_tw.push(get_tw(n - 1));
    }
    (out_p, out_s, out_tw)
}

/// Blender Curve/Tube Sweep using a twist-free Bishop (parallel-transport) frame.
/// Sweeps any 2D `(u, v)` cross-section profile along a 3D path with optional Catmull-Rom smoothing,
/// per-point scaling, and twist angles.
pub fn parametric_sweep(
    path: &[Vec3],
    profile: &[(f32, f32)],
    scales: Option<&[f32]>,
    twists_deg: Option<&[f32]>,
    smooth_subdivs: usize,
    closed_path: bool,
    cap_ends: bool,
) -> Mesh {
    if path.len() < 2 || profile.len() < 3 {
        return Mesh::empty();
    }
    let (pts, scs, tws) = subdivide_path_catmull(path, scales, twists_deg, smooth_subdivs, closed_path);
    let n = pts.len();
    if n < 2 {
        return Mesh::empty();
    }

    // Compute smooth tangents at every point
    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let t = if closed_path {
            let prev = pts[(i + n - 1) % n];
            let next = pts[(i + 1) % n];
            (next - prev).normalize()
        } else if i == 0 {
            (pts[1] - pts[0]).normalize()
        } else if i == n - 1 {
            (pts[n - 1] - pts[n - 2]).normalize()
        } else {
            (pts[i + 1] - pts[i - 1]).normalize()
        };
        tangents.push(if t.length() < 1e-6 { Vec3::Y } else { t });
    }

    // Initial Bishop frame normal perpendicular to tangent[0]
    let t0 = tangents[0];
    let up_ref = if t0.y.abs() < 0.92 { Vec3::Y } else { Vec3::X };
    let mut normal = t0.cross(up_ref).normalize();
    let mut binormal = t0.cross(normal).normalize();

    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(n);
    for i in 0..n {
        if i > 0 {
            let prev_t = tangents[i - 1];
            let curr_t = tangents[i];
            let axis = prev_t.cross(curr_t);
            let sin_a = axis.length();
            if sin_a > 1e-6 {
                let k = axis * (1.0 / sin_a);
                let cos_a = prev_t.dot(curr_t).clamp(-1.0, 1.0);
                let ang = sin_a.atan2(cos_a);
                // Rodrigues rotation of `normal` around `k` by `ang`
                let (sa, ca) = ang.sin_cos();
                normal = (normal * ca + k.cross(normal) * sa + k * (k.dot(normal) * (1.0 - ca))).normalize();
            }
            // Re-orthogonalize
            normal = (normal - curr_t * normal.dot(curr_t)).normalize();
            binormal = curr_t.cross(normal).normalize();
        }

        let sc = scs[i].max(0.001);
        let tw = tws[i].to_radians();
        let (st, ct) = tw.sin_cos();
        let u_axis = normal * ct + binormal * st;
        let v_axis = -normal * st + binormal * ct;

        let mut ring = Vec::with_capacity(profile.len());
        for &(pu, pv) in profile {
            ring.push(pts[i] + u_axis * (pu * sc) + v_axis * (pv * sc));
        }
        rings.push(ring);
    }

    if closed_path {
        // Stitch last ring back to first
        let mut closed_rings = rings;
        let first = closed_rings[0].clone();
        closed_rings.push(first);
        parametric_loft(&closed_rings, false, false, true)
    } else {
        parametric_loft(&rings, cap_ends, cap_ends, true)
    }
}

/// Extrude any 2D `(x, z)` polygon along Y (`[-depth/2, +depth/2]`) with optional multi-segment chamfer/bevel.
pub fn parametric_extrude_polygon(
    points_2d: &[(f32, f32)],
    depth: f32,
    bevel_size: f32,
    bevel_segments: usize,
) -> Mesh {
    if points_2d.len() < 3 {
        return Mesh::empty();
    }
    // Compute 2D centroid for clean inward bevel inset
    let mut cx = 0.0f32;
    let mut cz = 0.0f32;
    for &(x, z) in points_2d {
        cx += x;
        cz += z;
    }
    cx /= points_2d.len() as f32;
    cz /= points_2d.len() as f32;

    let half_d = (depth.abs().max(0.005)) * 0.5;
    let b_size = bevel_size.max(0.0).min(half_d * 0.48);
    let b_segs = if b_size > 1e-4 { bevel_segments.clamp(1, 6) } else { 0 };

    let make_ring = |y: f32, inset: f32| -> Vec<Vec3> {
        points_2d
            .iter()
            .map(|&(x, z)| {
                let dx = x - cx;
                let dz = z - cz;
                let len = (dx * dx + dz * dz).sqrt().max(1e-5);
                let shrink = ((len - inset).max(len * 0.15)) / len;
                Vec3::new(cx + dx * shrink, y, cz + dz * shrink)
            })
            .collect()
    };

    let mut rings = Vec::new();
    if b_segs == 0 {
        rings.push(make_ring(-half_d, 0.0));
        rings.push(make_ring(half_d, 0.0));
    } else {
        // Bottom bevel rings (from bottom cap outward)
        for s in 0..=b_segs {
            let t = (s as f32) / (b_segs as f32);
            let ang = t * (PI * 0.5);
            let y = -half_d + b_size * (1.0 - ang.cos());
            let inset = b_size * (1.0 - ang.sin());
            rings.push(make_ring(y, inset));
        }
        // Top bevel rings (from outer wall inward to top cap)
        for s in 0..=b_segs {
            let t = (s as f32) / (b_segs as f32);
            let ang = t * (PI * 0.5);
            let y = half_d - b_size + b_size * ang.sin();
            let inset = b_size * (1.0 - ang.cos());
            rings.push(make_ring(y, inset));
        }
    }

    parametric_loft(&rings, true, true, true)
}

#[derive(Debug, Clone)]
pub enum Modifier {
    Mirror(Axis),
    ArrayLinear { count: usize, offset: Vec3 },
    ArrayRadial { count: usize, radius: f32 },
    Subdivide { levels: usize },
    Bevel { amount: f32 },
}

/// Evaluates a non-destructive CAD modifier stack on a base mesh.
pub fn apply_modifiers(base: &Mesh, modifiers: &[Modifier]) -> Mesh {
    let mut current = base.clone();
    for m in modifiers {
        current = match *m {
            Modifier::Mirror(axis) => poly_ops::mirror_merge(&current, axis),
            Modifier::ArrayLinear { count, offset } => {
                let mut acc = current.clone();
                for i in 1..count.max(1) {
                    let mut copy = current.clone();
                    poly_ops::translate(&mut copy, offset * (i as f32));
                    acc = poly_ops::merge(&acc, &copy);
                }
                acc
            }
            Modifier::ArrayRadial { count, radius } => {
                let n = count.max(1);
                let mut acc = Mesh::empty();
                for i in 0..n {
                    let deg = 360.0 * (i as f32) / (n as f32);
                    let mut copy = current.clone();
                    poly_ops::translate(&mut copy, Vec3::new(radius, 0.0, 0.0));
                    poly_ops::rotate_euler_deg(&mut copy, Vec3::new(0.0, deg, 0.0));
                    acc = poly_ops::merge(&acc, &copy);
                }
                acc
            }
            Modifier::Subdivide { levels } => poly_ops::subdivide_catmull_clark(&current, levels),
            Modifier::Bevel { amount } => {
                let mut copy = current.clone();
                let all = copy.all_face_indices();
                poly_ops::bevel_faces(&mut copy, &all, amount);
                copy
            }
        };
    }
    current
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
    Union,
    Subtract,
    Intersect,
}

/// Point-in-mesh winding/raycast test along +X for closed triangle meshes.
fn point_inside_mesh(p: Vec3, verts: &[Vec3], tris: &[[usize; 3]]) -> bool {
    let mut hits = 0usize;
    let eps = 1e-6;
    for &[i0, i1, i2] in tris {
        let v0 = verts[i0];
        let v1 = verts[i1];
        let v2 = verts[i2];
        // Ray origin = p, dir = +X
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let h = Vec3::new(0.0, -e2.z, e2.y); // dir.cross(e2)
        let a = e1.dot(h);
        if a.abs() < eps { continue; }
        let f = 1.0 / a;
        let s = p - v0;
        let u = f * s.dot(h);
        if !(0.0..=1.0).contains(&u) { continue; }
        let q = s.cross(e1);
        let v = f * q.x; // dir.dot(q)
        if v < 0.0 || u + v > 1.0 { continue; }
        let t = f * e2.dot(q);
        if t > eps {
            hits += 1;
        }
    }
    hits % 2 == 1
}

/// Polynomial smooth minimum (Inigo Quilez) for organic metaball blending & filleted booleans.
#[inline]
pub fn sdf_smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-5 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b * (1.0 - h) + a * h - k * h * (1.0 - h)
}

#[inline]
pub fn sdf_smax(a: f32, b: f32, k: f32) -> f32 {
    -sdf_smin(-a, -b, k)
}

/// Analytical SDF primitive shapes for organic metaball sculpting and smooth CSG.
#[derive(Debug, Clone, Copy)]
pub enum SdfShape {
    Sphere { center: Vec3, radius: f32 },
    Ellipsoid { center: Vec3, radii: Vec3 },
    Capsule { a: Vec3, b: Vec3, radius: f32 },
    RoundBox { center: Vec3, half_extents: Vec3, round: f32 },
    Torus { center: Vec3, major_r: f32, minor_r: f32 },
}

impl SdfShape {
    pub fn eval(&self, p: Vec3) -> f32 {
        match *self {
            Self::Sphere { center, radius } => (p - center).length() - radius.max(1e-4),
            Self::Ellipsoid { center, radii } => {
                let r = Vec3::new(radii.x.max(1e-4), radii.y.max(1e-4), radii.z.max(1e-4));
                let q = p - center;
                let k0 = Vec3::new(q.x / r.x, q.y / r.y, q.z / r.z).length();
                if k0 < 1e-6 {
                    return -r.x.min(r.y).min(r.z);
                }
                let k1 = Vec3::new(q.x / (r.x * r.x), q.y / (r.y * r.y), q.z / (r.z * r.z)).length();
                k0 * (k0 - 1.0) / k1.max(1e-6)
            }
            Self::Capsule { a, b, radius } => {
                let pa = p - a;
                let ba = b - a;
                let denom = ba.dot(ba).max(1e-8);
                let h = (pa.dot(ba) / denom).clamp(0.0, 1.0);
                (pa - ba * h).length() - radius.max(1e-4)
            }
            Self::RoundBox { center, half_extents, round } => {
                let r = round.max(0.0);
                let b = Vec3::new(
                    (half_extents.x - r).max(1e-4),
                    (half_extents.y - r).max(1e-4),
                    (half_extents.z - r).max(1e-4),
                );
                let q = Vec3::new((p.x - center.x).abs(), (p.y - center.y).abs(), (p.z - center.z).abs()) - b;
                let outside = Vec3::new(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).length();
                let inside = q.x.max(q.y.max(q.z)).min(0.0);
                outside + inside - r
            }
            Self::Torus { center, major_r, minor_r } => {
                let q = p - center;
                let xz = (q.x * q.x + q.z * q.z).sqrt() - major_r.max(1e-4);
                (xz * xz + q.y * q.y).sqrt() - minor_r.max(1e-4)
            }
        }
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        match *self {
            Self::Sphere { center, radius } => {
                let r = radius.abs() + 0.05;
                (center - Vec3::new(r, r, r), center + Vec3::new(r, r, r))
            }
            Self::Ellipsoid { center, radii } => {
                let r = Vec3::new(radii.x.abs() + 0.05, radii.y.abs() + 0.05, radii.z.abs() + 0.05);
                (center - r, center + r)
            }
            Self::Capsule { a, b, radius } => {
                let r = radius.abs() + 0.05;
                let mn = Vec3::new(a.x.min(b.x) - r, a.y.min(b.y) - r, a.z.min(b.z) - r);
                let mx = Vec3::new(a.x.max(b.x) + r, a.y.max(b.y) + r, a.z.max(b.z) + r);
                (mn, mx)
            }
            Self::RoundBox { center, half_extents, round } => {
                let r = Vec3::new(
                    half_extents.x.abs() + round.abs() + 0.05,
                    half_extents.y.abs() + round.abs() + 0.05,
                    half_extents.z.abs() + round.abs() + 0.05,
                );
                (center - r, center + r)
            }
            Self::Torus { center, major_r, minor_r } => {
                let rxz = major_r.abs() + minor_r.abs() + 0.05;
                let ry = minor_r.abs() + 0.05;
                (center - Vec3::new(rxz, ry, rxz), center + Vec3::new(rxz, ry, rxz))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SdfCombineOp {
    Union,
    SmoothUnion,
    Subtract,
    SmoothSubtract,
    Intersect,
    SmoothIntersect,
}

#[derive(Debug, Clone, Copy)]
pub struct SdfPrimitive {
    pub shape: SdfShape,
    pub op: SdfCombineOp,
    pub blend_k: f32,
}

/// Surface Nets isosurface extractor: produces clean, watertight, smooth quad meshes from any SDF.
pub fn sdf_surface_nets<F: Fn(Vec3) -> f32>(min: Vec3, max: Vec3, resolution: usize, sdf: F) -> Mesh {
    let res = resolution.clamp(8, 64);
    let size = max - min;
    let max_dim = size.x.max(size.y).max(size.z).max(1e-4);
    let step = max_dim / (res as f32);

    let nx = ((size.x / step).ceil() as usize).clamp(4, 72);
    let ny = ((size.y / step).ceil() as usize).clamp(4, 72);
    let nz = ((size.z / step).ceil() as usize).clamp(4, 72);

    let gx = nx + 1;
    let gy = ny + 1;
    let gz = nz + 1;
    let g_idx = |x: usize, y: usize, z: usize| -> usize { (z * gy + y) * gx + x };
    let c_idx = |x: usize, y: usize, z: usize| -> usize { (z * ny + y) * nx + x };

    let mut field = vec![0.0f32; gx * gy * gz];
    for z in 0..gz {
        let pz = min.z + (z as f32) * step;
        for y in 0..gy {
            let py = min.y + (y as f32) * step;
            for x in 0..gx {
                let px = min.x + (x as f32) * step;
                field[g_idx(x, y, z)] = sdf(Vec3::new(px, py, pz));
            }
        }
    }

    const CORNERS: [[usize; 3]; 8] = [
        [0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0],
        [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1],
    ];
    const EDGES: [[usize; 2]; 12] = [
        [0, 1], [1, 2], [2, 3], [3, 0],
        [4, 5], [5, 6], [6, 7], [7, 4],
        [0, 4], [1, 5], [2, 6], [3, 7],
    ];

    let mut cell_vert: Vec<i32> = vec![-1; nx * ny * nz];
    let mut verts: Vec<Vec3> = Vec::new();

    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let mut vals = [0.0f32; 8];
                let mut neg = 0usize;
                for (i, c) in CORNERS.iter().enumerate() {
                    let v = field[g_idx(x + c[0], y + c[1], z + c[2])];
                    vals[i] = v;
                    if v < 0.0 { neg += 1; }
                }
                if neg == 0 || neg == 8 { continue; }

                let mut sum = Vec3::ZERO;
                let mut count = 0usize;
                for &[a, b] in &EDGES {
                    let va = vals[a];
                    let vb = vals[b];
                    if (va < 0.0) != (vb < 0.0) {
                        let denom = va - vb;
                        let t = if denom.abs() > 1e-7 { (va / denom).clamp(0.0, 1.0) } else { 0.5 };
                        let ca = CORNERS[a];
                        let cb = CORNERS[b];
                        let px = min.x + ((x + ca[0]) as f32 + ((cb[0] as f32) - (ca[0] as f32)) * t) * step;
                        let py = min.y + ((y + ca[1]) as f32 + ((cb[1] as f32) - (ca[1] as f32)) * t) * step;
                        let pz = min.z + ((z + ca[2]) as f32 + ((cb[2] as f32) - (ca[2] as f32)) * t) * step;
                        sum += Vec3::new(px, py, pz);
                        count += 1;
                    }
                }
                if count > 0 {
                    cell_vert[c_idx(x, y, z)] = verts.len() as i32;
                    verts.push(sum * (1.0 / (count as f32)));
                }
            }
        }
    }

    let mut faces: Vec<Vec<usize>> = Vec::new();

    // Emit quads for sign-changing interior edges along X, Y, Z
    // 1. X-aligned edges (x -> x+1) at grid (y, z) for y in 1..ny, z in 1..nz
    for z in 1..nz {
        for y in 1..ny {
            for x in 0..nx {
                let v0 = field[g_idx(x, y, z)];
                let v1 = field[g_idx(x + 1, y, z)];
                if (v0 < 0.0) == (v1 < 0.0) { continue; }
                let q0 = cell_vert[c_idx(x, y - 1, z - 1)];
                let q1 = cell_vert[c_idx(x, y,     z - 1)];
                let q2 = cell_vert[c_idx(x, y,     z)];
                let q3 = cell_vert[c_idx(x, y - 1, z)];
                if q0 >= 0 && q1 >= 0 && q2 >= 0 && q3 >= 0 {
                    if v0 < 0.0 {
                        faces.push(vec![q0 as usize, q1 as usize, q2 as usize, q3 as usize]);
                    } else {
                        faces.push(vec![q3 as usize, q2 as usize, q1 as usize, q0 as usize]);
                    }
                }
            }
        }
    }

    // 2. Y-aligned edges (y -> y+1) at grid (x, z) for x in 1..nx, z in 1..nz
    for z in 1..nz {
        for y in 0..ny {
            for x in 1..nx {
                let v0 = field[g_idx(x, y, z)];
                let v1 = field[g_idx(x, y + 1, z)];
                if (v0 < 0.0) == (v1 < 0.0) { continue; }
                let q0 = cell_vert[c_idx(x - 1, y, z - 1)];
                let q1 = cell_vert[c_idx(x - 1, y, z)];
                let q2 = cell_vert[c_idx(x,     y, z)];
                let q3 = cell_vert[c_idx(x,     y, z - 1)];
                if q0 >= 0 && q1 >= 0 && q2 >= 0 && q3 >= 0 {
                    if v0 < 0.0 {
                        faces.push(vec![q0 as usize, q1 as usize, q2 as usize, q3 as usize]);
                    } else {
                        faces.push(vec![q3 as usize, q2 as usize, q1 as usize, q0 as usize]);
                    }
                }
            }
        }
    }

    // 3. Z-aligned edges (z -> z+1) at grid (x, y) for x in 1..nx, y in 1..ny
    for z in 0..nz {
        for y in 1..ny {
            for x in 1..nx {
                let v0 = field[g_idx(x, y, z)];
                let v1 = field[g_idx(x, y, z + 1)];
                if (v0 < 0.0) == (v1 < 0.0) { continue; }
                let q0 = cell_vert[c_idx(x - 1, y - 1, z)];
                let q1 = cell_vert[c_idx(x,     y - 1, z)];
                let q2 = cell_vert[c_idx(x,     y,     z)];
                let q3 = cell_vert[c_idx(x - 1, y,     z)];
                if q0 >= 0 && q1 >= 0 && q2 >= 0 && q3 >= 0 {
                    if v0 < 0.0 {
                        faces.push(vec![q0 as usize, q1 as usize, q2 as usize, q3 as usize]);
                    } else {
                        faces.push(vec![q3 as usize, q2 as usize, q1 as usize, q0 as usize]);
                    }
                }
            }
        }
    }

    Mesh::new(verts, faces)
}

/// Build an organic SDF Sculpt / Metaball mesh from analytical primitives with smooth blending.
pub fn parametric_sdf_sculpt(prims: &[SdfPrimitive], resolution: usize, smooth_iters: usize) -> Mesh {
    if prims.is_empty() {
        return Mesh::empty();
    }
    let mut bounds = Aabb::empty();
    let mut max_k = 0.0f32;
    for p in prims {
        let (mn, mx) = p.shape.bounds();
        bounds.expand(mn);
        bounds.expand(mx);
        max_k = max_k.max(p.blend_k.abs());
    }
    if !bounds.is_valid() {
        return Mesh::empty();
    }
    let pad = (bounds.size().length() * 0.08 + max_k * 0.5).max(0.12);
    let min = bounds.min - Vec3::new(pad, pad, pad);
    let max = bounds.max + Vec3::new(pad, pad, pad);

    let mut mesh = sdf_surface_nets(min, max, resolution, |pt| {
        let mut d = prims[0].shape.eval(pt);
        for pr in &prims[1..] {
            let dp = pr.shape.eval(pt);
            d = match pr.op {
                SdfCombineOp::Union => d.min(dp),
                SdfCombineOp::SmoothUnion => sdf_smin(d, dp, pr.blend_k),
                SdfCombineOp::Subtract => d.max(-dp),
                SdfCombineOp::SmoothSubtract => sdf_smax(d, -dp, pr.blend_k),
                SdfCombineOp::Intersect => d.max(dp),
                SdfCombineOp::SmoothIntersect => sdf_smax(d, dp, pr.blend_k),
            };
        }
        d
    });
    if smooth_iters > 0 && !mesh.vertices.is_empty() {
        poly_ops::laplacian_smooth(&mut mesh, smooth_iters.min(6), 0.25);
    }
    mesh
}

/// Exact squared distance from point `p` to triangle `(a, b, c)`.
#[inline]
fn point_tri_dist_sq(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 { return ap.dot(ap); }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 { return bp.dot(bp); }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-8);
        let q = a + ab * v - p;
        return q.dot(q);
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 { return cp.dot(cp); }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-8);
        let q = a + ac * w - p;
        return q.dot(q);
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-8);
        let q = b + (c - b) * w - p;
        return q.dot(q);
    }

    let denom = (va + vb + vc).max(1e-8);
    let v = vb / denom;
    let w = vc / denom;
    let q = a + ab * v + ac * w - p;
    q.dot(q)
}

fn signed_distance_mesh(p: Vec3, verts: &[Vec3], tris: &[[usize; 3]], mesh_aabb: &Aabb) -> f32 {
    let mut best_sq = f32::MAX;
    for &[i0, i1, i2] in tris {
        let d2 = point_tri_dist_sq(p, verts[i0], verts[i1], verts[i2]);
        if d2 < best_sq {
            best_sq = d2;
        }
    }
    let dist = best_sq.sqrt();
    let inside = p.x >= mesh_aabb.min.x && p.x <= mesh_aabb.max.x
        && p.y >= mesh_aabb.min.y && p.y <= mesh_aabb.max.y
        && p.z >= mesh_aabb.min.z && p.z <= mesh_aabb.max.z
        && point_inside_mesh(p, verts, tris);
    if inside { -dist } else { dist }
}

/// Smooth Surface-Nets SDF CSG Boolean (Union / Subtract / Intersect) with optional smooth fillet `smooth_k`.
pub fn csg_boolean_smooth(a: &Mesh, b: &Mesh, op: BooleanOp, resolution: usize, smooth_k: f32) -> Mesh {
    let aabb_a = a.bounds();
    let aabb_b = b.bounds();
    let mut bounds = Aabb::empty();
    if aabb_a.is_valid() { bounds.expand(aabb_a.min); bounds.expand(aabb_a.max); }
    if aabb_b.is_valid() { bounds.expand(aabb_b.min); bounds.expand(aabb_b.max); }
    if !bounds.is_valid() {
        return Mesh::empty();
    }
    let pad = (bounds.size().length() * 0.07 + smooth_k.abs() * 0.5).max(0.08);
    let min = bounds.min - Vec3::new(pad, pad, pad);
    let max = bounds.max + Vec3::new(pad, pad, pad);

    let tris_a = a.triangulate();
    let tris_b = b.triangulate();
    let k = smooth_k.max(0.0);

    let mut mesh = sdf_surface_nets(min, max, resolution, |p| {
        let da = signed_distance_mesh(p, &a.vertices, &tris_a, &aabb_a);
        let db = signed_distance_mesh(p, &b.vertices, &tris_b, &aabb_b);
        match op {
            BooleanOp::Union => sdf_smin(da, db, k),
            BooleanOp::Subtract => sdf_smax(da, -db, k),
            BooleanOp::Intersect => sdf_smax(da, db, k),
        }
    });
    if !mesh.vertices.is_empty() && k > 1e-4 {
        poly_ops::laplacian_smooth(&mut mesh, 1, 0.22);
    }
    mesh
}

/// Robust watertight smooth SDF CSG Boolean (Union / Subtract / Intersect).
pub fn csg_boolean(a: &Mesh, b: &Mesh, op: BooleanOp, resolution: usize) -> Mesh {
    csg_boolean_smooth(a, b, op, resolution, 0.0)
}
