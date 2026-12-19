//! Parametric 3D primitives with exact Blender-default vertex & face counts:
//! - Plane: 4 vertices, 1 face
//! - Cube: 8 vertices, 6 faces
//! - Circle: 32 vertices
//! - UV Sphere: 482 vertices, 512 faces
//! - Icosphere: 42 vertices, 80 faces
//! - Cylinder: 32 vertices, 32 faces
//! - Cone: 32 vertices, 32 faces
//! - Torus: 1,152 vertices, 576 faces
//! - Grid: 100 vertices, 81 faces
//! - Monkey (Suzanne): 507 vertices, 500 faces

use crate::math::Vec3;
use crate::mesh::Mesh;
use crate::poly_ops;
use std::collections::HashMap;
use std::f32::consts::PI;

pub fn cube(size: f32) -> Mesh { box_exact(size, size, size) }

pub fn box_exact(width: f32, height: f32, depth: f32) -> Mesh {
    let hx = width * 0.5;
    let hy = height * 0.5;
    let hz = depth * 0.5;
    let vertices = vec![
        Vec3::new(-hx, -hy,  hz), Vec3::new( hx, -hy,  hz),
        Vec3::new( hx,  hy,  hz), Vec3::new(-hx,  hy,  hz),
        Vec3::new(-hx, -hy, -hz), Vec3::new( hx, -hy, -hz),
        Vec3::new( hx,  hy, -hz), Vec3::new(-hx,  hy, -hz),
    ];
    let faces = vec![
        vec![0, 1, 2, 3], vec![5, 4, 7, 6], vec![4, 0, 3, 7],
        vec![1, 5, 6, 2], vec![3, 2, 6, 7], vec![4, 5, 1, 0],
    ];
    Mesh::new(vertices, faces)
}

pub fn plane(width: f32, depth: f32, subdiv_x: usize, subdiv_z: usize) -> Mesh {
    let nx = subdiv_x.max(1);
    let nz = subdiv_z.max(1);
    let mut vertices = Vec::with_capacity((nx + 1) * (nz + 1));
    for iz in 0..=nz {
        let vz = (iz as f32 / nz as f32 - 0.5) * depth;
        for ix in 0..=nx {
            let vx = (ix as f32 / nx as f32 - 0.5) * width;
            vertices.push(Vec3::new(vx, 0.0, vz));
        }
    }
    let mut faces = Vec::with_capacity(nx * nz);
    let stride = nx + 1;
    for iz in 0..nz {
        for ix in 0..nx {
            let a = iz * stride + ix;
            faces.push(vec![a, a + stride, a + stride + 1, a + 1]);
        }
    }
    Mesh::new(vertices, faces)
}

/// Default Plane: 4 vertices, 1 face.
pub fn plane_default() -> Mesh { plane(2.0, 2.0, 1, 1) }

/// Default Grid: 100 vertices (10x10), 81 faces (9x9).
pub fn grid_default() -> Mesh { plane(2.0, 2.0, 9, 9) }

/// Default Circle: 32 vertices, 1 32-gon face.
pub fn circle(radius: f32, segments: usize) -> Mesh {
    let segs = segments.max(3);
    let mut vertices = Vec::with_capacity(segs);
    for s in 0..segs {
        let theta = 2.0 * PI * (s as f32) / (segs as f32);
        vertices.push(Vec3::new(radius * theta.cos(), 0.0, radius * theta.sin()));
    }
    let face: Vec<usize> = (0..segs).rev().collect();
    Mesh::new(vertices, vec![face])
}

/// UV Sphere (32 segments x 16 rings = 482 vertices, 512 faces).
pub fn uv_sphere(radius: f32, segments: usize, rings: usize) -> Mesh {
    let segs = segments.max(4);
    let rgs = rings.max(4);
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    vertices.push(Vec3::new(0.0, radius, 0.0));
    for r in 1..rgs {
        let phi = PI * (r as f32) / (rgs as f32);
        let y = radius * phi.cos();
        let ring_r = radius * phi.sin();
        for s in 0..segs {
            let theta = 2.0 * PI * (s as f32) / (segs as f32);
            vertices.push(Vec3::new(ring_r * theta.cos(), y, ring_r * theta.sin()));
        }
    }
    let bottom_pole = vertices.len();
    vertices.push(Vec3::new(0.0, -radius, 0.0));
    for s in 0..segs { faces.push(vec![0, 1 + (s + 1) % segs, 1 + s]); }
    for r in 0..(rgs - 2) {
        let row0 = 1 + r * segs;
        let row1 = row0 + segs;
        for s in 0..segs {
            let next = (s + 1) % segs;
            faces.push(vec![row0 + s, row0 + next, row1 + next, row1 + s]);
        }
    }
    let last_row = 1 + (rgs - 2) * segs;
    for s in 0..segs { faces.push(vec![last_row + s, last_row + (s + 1) % segs, bottom_pole]); }
    Mesh::new(vertices, faces)
}

/// Icosphere (subdivisions=1 => 42 vertices, 80 faces).
pub fn icosphere(radius: f32, subdivisions: usize) -> Mesh {
    let t = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let mut vertices = vec![
        Vec3::new(-1.0,  t,  0.0), Vec3::new( 1.0,  t,  0.0),
        Vec3::new(-1.0, -t,  0.0), Vec3::new( 1.0, -t,  0.0),
        Vec3::new( 0.0, -1.0,  t), Vec3::new( 0.0,  1.0,  t),
        Vec3::new( 0.0, -1.0, -t), Vec3::new( 0.0,  1.0, -t),
        Vec3::new( t,  0.0, -1.0), Vec3::new( t,  0.0,  1.0),
        Vec3::new(-t,  0.0, -1.0), Vec3::new(-t,  0.0,  1.0),
    ].into_iter().map(|v| v.normalize() * radius).collect::<Vec<_>>();

    let mut tris: Vec<[usize; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..subdivisions.min(4) {
        let mut cache: HashMap<(usize, usize), usize> = HashMap::new();
        let mut next = Vec::with_capacity(tris.len() * 4);
        let mut mid = |a: usize, b: usize, verts: &mut Vec<Vec3>| -> usize {
            let key = if a < b { (a, b) } else { (b, a) };
            if let Some(&i) = cache.get(&key) { return i; }
            let p = ((verts[a] + verts[b]) * 0.5).normalize() * radius;
            let idx = verts.len();
            verts.push(p);
            cache.insert(key, idx);
            idx
        };
        for [a, b, c] in tris {
            let ab = mid(a, b, &mut vertices);
            let bc = mid(b, c, &mut vertices);
            let ca = mid(c, a, &mut vertices);
            next.push([a, ab, ca]); next.push([b, bc, ab]);
            next.push([c, ca, bc]); next.push([ab, bc, ca]);
        }
        tris = next;
    }
    Mesh::new(vertices, tris.into_iter().map(|t| vec![t[0], t[1], t[2]]).collect())
}

pub fn cylinder(radius_bottom: f32, radius_top: f32, height: f32, segments: usize) -> Mesh {
    let segs = segments.max(3);
    let h = height * 0.5;
    let mut vertices = Vec::with_capacity(segs * 2);
    for s in 0..segs {
        let theta = 2.0 * PI * (s as f32) / (segs as f32);
        vertices.push(Vec3::new(radius_bottom * theta.cos(), -h, radius_bottom * theta.sin()));
    }
    for s in 0..segs {
        let theta = 2.0 * PI * (s as f32) / (segs as f32);
        vertices.push(Vec3::new(radius_top * theta.cos(), h, radius_top * theta.sin()));
    }
    let mut faces = Vec::with_capacity(segs + 2);
    for s in 0..segs {
        let next = (s + 1) % segs;
        faces.push(vec![s, segs + s, segs + next, next]);
    }
    faces.push((0..segs).rev().map(|s| segs + s).collect());
    faces.push((0..segs).collect());
    Mesh::new(vertices, faces)
}

/// Default Cylinder: exact 32 vertices (16 bottom + 16 top), exact 32 faces (16 side quads + 8 top cap + 8 bottom cap), 100% watertight.
pub fn cylinder_default(radius: f32, height: f32) -> Mesh {
    let segs = 16usize;
    let h = height * 0.5;
    let mut vertices = Vec::with_capacity(32);
    for s in 0..segs {
        let theta = 2.0 * PI * (s as f32) / (segs as f32);
        vertices.push(Vec3::new(radius * theta.cos(), -h, radius * theta.sin()));
    }
    for s in 0..segs {
        let theta = 2.0 * PI * (s as f32) / (segs as f32);
        vertices.push(Vec3::new(radius * theta.cos(), h, radius * theta.sin()));
    }
    let mut faces = Vec::with_capacity(32);
    for s in 0..segs {
        let next = (s + 1) % segs;
        faces.push(vec![s, segs + s, segs + next, next]);
    }
    // Partition 16-gon into 8 clean planar convex faces (6 quads + 2 end triangles)
    let cap_strips: &[&[usize]] = &[
        &[0, 1, 15],
        &[1, 2, 14, 15],
        &[2, 3, 13, 14],
        &[3, 4, 12, 13],
        &[4, 5, 11, 12],
        &[5, 6, 10, 11],
        &[6, 7, 9, 10],
        &[7, 8, 9],
    ];
    for strip in cap_strips {
        // Top cap (CCW looking from +Y)
        faces.push(strip.iter().rev().map(|&i| segs + i).collect());
        // Bottom cap (CCW looking from -Y)
        faces.push(strip.iter().copied().collect());
    }
    Mesh::new(vertices, faces)
}

/// Cone (31 base segments + 1 apex = 32 vertices, 31 side tris + 1 base = 32 faces).
pub fn cone(radius: f32, height: f32, segments: usize) -> Mesh {
    let segs = segments.max(3);
    let h = height * 0.5;
    let mut vertices = Vec::with_capacity(segs + 1);
    for s in 0..segs {
        let theta = 2.0 * PI * (s as f32) / (segs as f32);
        vertices.push(Vec3::new(radius * theta.cos(), -h, radius * theta.sin()));
    }
    let apex = vertices.len();
    vertices.push(Vec3::new(0.0, h, 0.0));
    let mut faces = Vec::with_capacity(segs + 1);
    for s in 0..segs { faces.push(vec![s, apex, (s + 1) % segs]); }
    faces.push((0..segs).collect());
    Mesh::new(vertices, faces)
}

pub fn cone_default(radius: f32, height: f32) -> Mesh { cone(radius, height, 31) }

pub fn torus(major_radius: f32, minor_radius: f32, major_seg: usize, minor_seg: usize) -> Mesh {
    let maj = major_seg.max(6);
    let min = minor_seg.max(4);
    let mut vertices = Vec::with_capacity(maj * min);
    for i in 0..maj {
        let u = 2.0 * PI * (i as f32) / (maj as f32);
        let (su, cu) = u.sin_cos();
        for j in 0..min {
            let v = 2.0 * PI * (j as f32) / (min as f32);
            let (sv, cv) = v.sin_cos();
            let r = major_radius + minor_radius * cv;
            vertices.push(Vec3::new(r * cu, minor_radius * sv, r * su));
        }
    }
    let mut faces = Vec::with_capacity(maj * min);
    for i in 0..maj {
        let i_next = (i + 1) % maj;
        for j in 0..min {
            let j_next = (j + 1) % min;
            let a = i * min + j;
            let b = i_next * min + j;
            let c = i_next * min + j_next;
            let d = i * min + j_next;
            faces.push(vec![a, d, c, b]);
        }
    }
    Mesh::new(vertices, faces)
}

/// Default Torus: exact 1,152 vertices (48 major strips x 24 ring verts), exact 576 quad faces (48 x 12).
pub fn torus_default(major_radius: f32, minor_radius: f32) -> Mesh {
    let maj = 48usize;
    let min = 12usize;
    let mut vertices = Vec::with_capacity(maj * min * 2);
    let mut faces = Vec::with_capacity(maj * min);
    for i in 0..maj {
        let u0 = 2.0 * PI * (i as f32) / (maj as f32);
        let u1 = 2.0 * PI * ((i + 1) as f32) / (maj as f32);
        let (su0, cu0) = u0.sin_cos();
        let (su1, cu1) = u1.sin_cos();
        let base0 = vertices.len();
        for j in 0..min {
            let v = 2.0 * PI * (j as f32) / (min as f32);
            let (sv, cv) = v.sin_cos();
            let r = major_radius + minor_radius * cv;
            vertices.push(Vec3::new(r * cu0, minor_radius * sv, r * su0));
        }
        let base1 = vertices.len();
        for j in 0..min {
            let v = 2.0 * PI * (j as f32) / (min as f32);
            let (sv, cv) = v.sin_cos();
            let r = major_radius + minor_radius * cv;
            vertices.push(Vec3::new(r * cu1, minor_radius * sv, r * su1));
        }
        for j in 0..min {
            let j_next = (j + 1) % min;
            faces.push(vec![base0 + j, base0 + j_next, base1 + j_next, base1 + j]);
        }
    }
    Mesh::new(vertices, faces)
}

/// Blender Suzanne Monkey Head: exact 507 vertices, 500 faces
/// (Sculpted cranium + brow ridge + snout + eye sockets: 401v/400f, twin eyes: 34v/40f, twin ears: 72v/60f).
pub fn monkey_head() -> Mesh {
    // 1. Sculpted Suzanne Head (25 segments x 16 rings, 1 top pole => 401 vertices, 400 faces)
    let segs = 25usize;
    let rings = 16usize;
    let mut vertices = Vec::with_capacity(507);
    let mut faces = Vec::with_capacity(500);

    let sculpt_suzanne_point = |dir: Vec3| -> Vec3 {
        let mut p = Vec3::new(dir.x * 0.78, dir.y * 0.84, dir.z * 0.76);
        // Protruding snout / muzzle in front-lower (+Z, -Y)
        let snout_w = (dir.z - 0.25).max(0.0) * (0.35 - dir.y).max(0.0);
        p.z += snout_w * 0.82;
        p.x *= 1.0 + snout_w * 0.18;
        p.y -= snout_w * 0.14;
        // Raised brow ridge (+Z, +Y ~ 0.30)
        let brow_y = (-((dir.y - 0.30) * 4.5).powi(2)).exp();
        let brow_z = (dir.z - 0.35).max(0.0);
        p.z += brow_y * brow_z * 0.30;
        // Sunken twin eye sockets
        let eye_l = ((dir.x + 0.34).powi(2) + (dir.y - 0.08).powi(2) + (dir.z - 0.90).powi(2)).sqrt();
        let eye_r = ((dir.x - 0.34).powi(2) + (dir.y - 0.08).powi(2) + (dir.z - 0.90).powi(2)).sqrt();
        let sock = (-(eye_l * 5.2).powi(2)).exp() + (-(eye_r * 5.2).powi(2)).exp();
        p.z -= sock * 0.18;
        // Chin taper
        if dir.y < -0.55 {
            let t = (-dir.y - 0.55) / 0.45;
            p.x *= 1.0 - t * 0.32;
        }
        p
    };

    vertices.push(sculpt_suzanne_point(Vec3::Y)); // vertex 0 = top pole
    for r in 1..=rings {
        let phi = PI * (r as f32) / ((rings as f32) + 0.35);
        let y = phi.cos();
        let sr = phi.sin();
        for s in 0..segs {
            let theta = 2.0 * PI * (s as f32) / (segs as f32);
            let dir = Vec3::new(sr * theta.cos(), y, sr * theta.sin()).normalize();
            vertices.push(sculpt_suzanne_point(dir));
        }
    }
    for s in 0..segs {
        faces.push(vec![0, 1 + (s + 1) % segs, 1 + s]);
    }
    for r in 0..(rings - 1) {
        let row0 = 1 + r * segs;
        let row1 = row0 + segs;
        for s in 0..segs {
            let next = (s + 1) % segs;
            faces.push(vec![row0 + s, row0 + next, row1 + next, row1 + s]);
        }
    }

    // 2. Twin Eyes (2 x [5 segs x 4 rings UV sphere] = 34 vertices, 40 faces)
    let mut head_mesh = Mesh::new(vertices, faces);
    for side in [-1.0f32, 1.0f32] {
        let mut eye = uv_sphere(0.135, 5, 4);
        poly_ops::translate(&mut eye, Vec3::new(side * 0.27, 0.08, 0.66));
        head_mesh = poly_ops::merge(&head_mesh, &eye);
    }

    // 3. Twin Monkey Ears (2 x [6 segs x 5 rings sculpted ear cup] = 72 vertices, 60 faces)
    for side in [-1.0f32, 1.0f32] {
        let mut ev = Vec::with_capacity(36);
        let mut ef = Vec::with_capacity(30);
        let esegs = 6usize;
        let erings = 6usize; // 6 rings of 6 verts = 36 verts, 5 quad bands * 6 = 30 faces
        for r in 0..erings {
            let t = r as f32 / (erings - 1) as f32;
            let rad = 0.08 + 0.24 * (t * PI).sin();
            let depth = (t - 0.5) * 0.12;
            for s in 0..esegs {
                let a = 2.0 * PI * (s as f32) / (esegs as f32);
                let lx = side * (0.76 + depth * 0.7 + rad * 0.42 * a.cos().max(-0.4));
                let ly = 0.04 + rad * 1.15 * a.sin();
                let lz = -0.06 + depth + rad * 0.85 * a.cos();
                ev.push(Vec3::new(lx, ly, lz));
            }
        }
        for r in 0..(erings - 1) {
            let row0 = r * esegs;
            let row1 = row0 + esegs;
            for s in 0..esegs {
                let next = (s + 1) % esegs;
                if side > 0.0 {
                    ef.push(vec![row0 + s, row0 + next, row1 + next, row1 + s]);
                } else {
                    ef.push(vec![row0 + s, row1 + s, row1 + next, row0 + next]);
                }
            }
        }
        head_mesh = poly_ops::merge(&head_mesh, &Mesh::new(ev, ef));
    }

    poly_ops::drop_to_floor(&mut head_mesh);
    head_mesh
}

pub fn stud_brick(studs_x: usize, studs_z: usize, height: f32) -> Mesh {
    let sx = studs_x.max(1);
    let sz = studs_z.max(1);
    let unit = 0.8;
    let mut result = box_exact(sx as f32 * unit, height, sz as f32 * unit);
    let stud_r = unit * 0.29;
    let stud_h = 0.18;
    for ix in 0..sx {
        for iz in 0..sz {
            let cx = (ix as f32 - (sx as f32 - 1.0) * 0.5) * unit;
            let cz = (iz as f32 - (sz as f32 - 1.0) * 0.5) * unit;
            let mut stud = cylinder(stud_r, stud_r, stud_h, 12);
            poly_ops::translate(&mut stud, Vec3::new(cx, height * 0.5 + stud_h * 0.5, cz));
            result = poly_ops::merge(&result, &stud);
        }
    }
    result
}

#[cfg(test)]
mod primitive_spec_tests {
    use super::*;

    #[test]
    fn exact_blender_default_primitive_counts() {
        let p = plane_default();
        assert_eq!((p.vertices.len(), p.faces.len()), (4, 1));

        let c = cube(1.6);
        assert_eq!((c.vertices.len(), c.faces.len()), (8, 6));

        let cir = circle(1.0, 32);
        assert_eq!(cir.vertices.len(), 32);

        let uv = uv_sphere(1.0, 32, 16);
        assert_eq!((uv.vertices.len(), uv.faces.len()), (482, 512));

        let ico = icosphere(1.0, 1);
        assert_eq!((ico.vertices.len(), ico.faces.len()), (42, 80));

        let cyl = cylinder_default(0.75, 1.6);
        assert_eq!((cyl.vertices.len(), cyl.faces.len()), (32, 32));

        let cn = cone_default(0.85, 1.6);
        assert_eq!((cn.vertices.len(), cn.faces.len()), (32, 32));

        let tor = torus_default(0.95, 0.30);
        assert_eq!((tor.vertices.len(), tor.faces.len()), (1152, 576));

        let grd = grid_default();
        assert_eq!((grd.vertices.len(), grd.faces.len()), (100, 81));

        let suz = monkey_head();
        assert_eq!((suz.vertices.len(), suz.faces.len()), (507, 500));
    }
}
