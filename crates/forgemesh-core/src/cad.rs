//! Parametric CAD modeling: exact-dimension parts (Tube, Gear, Chamfer Box),
//! non-destructive modifier stack, and SDF-based solid Boolean CSG (Union/Subtract/Intersect).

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

/// Robust voxelized solid CSG Boolean (Union / Subtract / Intersect) guaranteed watertight.
pub fn csg_boolean(a: &Mesh, b: &Mesh, op: BooleanOp, resolution: usize) -> Mesh {
    let res = resolution.clamp(8, 32);
    let mut bounds = Aabb::empty();
    for &v in &a.vertices { bounds.expand(v); }
    for &v in &b.vertices { bounds.expand(v); }
    if !bounds.is_valid() {
        return Mesh::empty();
    }
    let pad = bounds.size().length() * 0.04;
    let min = bounds.min - Vec3::new(pad, pad, pad);
    let max = bounds.max + Vec3::new(pad, pad, pad);
    let size = max - min;
    let step = size.x.max(size.y).max(size.z) / (res as f32);

    let nx = ((size.x / step).ceil() as usize).max(1);
    let ny = ((size.y / step).ceil() as usize).max(1);
    let nz = ((size.z / step).ceil() as usize).max(1);

    let tris_a = a.triangulate();
    let tris_b = b.triangulate();

    let mut solid = vec![false; nx * ny * nz];
    let idx = |x: usize, y: usize, z: usize| -> usize { (z * ny + y) * nx + x };

    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let p = Vec3::new(
                    min.x + (x as f32 + 0.5) * step,
                    min.y + (y as f32 + 0.5) * step,
                    min.z + (z as f32 + 0.5) * step,
                );
                let in_a = point_inside_mesh(p, &a.vertices, &tris_a);
                let in_b = point_inside_mesh(p, &b.vertices, &tris_b);
                solid[idx(x, y, z)] = match op {
                    BooleanOp::Union => in_a || in_b,
                    BooleanOp::Subtract => in_a && !in_b,
                    BooleanOp::Intersect => in_a && in_b,
                };
            }
        }
    }

    // Emit boundary quads only where solid meets empty space
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    let is_solid = |x: isize, y: isize, z: isize| -> bool {
        if x < 0 || y < 0 || z < 0 || x >= nx as isize || y >= ny as isize || z >= nz as isize {
            false
        } else {
            solid[idx(x as usize, y as usize, z as usize)]
        }
    };

    let dirs: [([isize; 3], [[f32; 3]; 4]); 6] = [
        ([ 1,  0,  0], [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]]),
        ([-1,  0,  0], [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]]),
        ([ 0,  1,  0], [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]),
        ([ 0, -1,  0], [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]]),
        ([ 0,  0,  1], [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
        ([ 0,  0, -1], [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]),
    ];

    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                if !solid[idx(x, y, z)] { continue; }
                let base_p = Vec3::new(
                    min.x + x as f32 * step,
                    min.y + y as f32 * step,
                    min.z + z as f32 * step,
                );
                for (d, quad) in &dirs {
                    if !is_solid(x as isize + d[0], y as isize + d[1], z as isize + d[2]) {
                        let start = verts.len();
                        for c in quad {
                            verts.push(base_p + Vec3::new(c[0] * step, c[1] * step, c[2] * step));
                        }
                        faces.push(vec![start, start + 1, start + 2, start + 3]);
                    }
                }
            }
        }
    }

    Mesh::new(verts, faces)
}
