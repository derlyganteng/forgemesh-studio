//! Digital sculpting brush engine (Nomad Sculpt style) with smoothstep falloff & X-symmetry.

use crate::math::Vec3;
use crate::mesh::Mesh;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SculptBrushKind {
    Clay,
    Inflate,
    Grab,
    Smooth,
    Flatten,
    Crease,
}

#[derive(Debug, Clone, Copy)]
pub struct SculptBrush {
    pub kind: SculptBrushKind,
    pub radius: f32,
    pub strength: f32,
    pub symmetry_x: bool,
    pub invert: bool,
}

impl Default for SculptBrush {
    fn default() -> Self {
        Self {
            kind: SculptBrushKind::Clay,
            radius: 0.45,
            strength: 0.25,
            symmetry_x: true,
            invert: false,
        }
    }
}

fn smoothstep_falloff(dist: f32, radius: f32) -> f32 {
    if dist >= radius || radius <= 1e-6 {
        return 0.0;
    }
    let t = 1.0 - (dist / radius);
    t * t * (3.0 - 2.0 * t)
}

/// Applies a sculpting brush dab at `center` (with optional `drag_delta` for Grab).
pub fn apply_stroke(mesh: &mut Mesh, center: Vec3, drag_delta: Vec3, brush: SculptBrush) -> usize {
    let mut touched = apply_single_dab(mesh, center, drag_delta, brush);
    if brush.symmetry_x && center.x.abs() > 1e-4 {
        let sym_center = Vec3::new(-center.x, center.y, center.z);
        let sym_delta = Vec3::new(-drag_delta.x, drag_delta.y, drag_delta.z);
        touched += apply_single_dab(mesh, sym_center, sym_delta, brush);
    }
    touched
}

fn apply_single_dab(mesh: &mut Mesh, center: Vec3, drag_delta: Vec3, brush: SculptBrush) -> usize {
    let normals = mesh.compute_vertex_normals();
    let sign = if brush.invert { -1.0 } else { 1.0 };
    let r = brush.radius.max(1e-4);

    // Precompute average plane for Flatten
    let mut avg_pos = Vec3::ZERO;
    let mut avg_n = Vec3::ZERO;
    let mut w_sum = 0.0;
    for (i, &v) in mesh.vertices.iter().enumerate() {
        let w = smoothstep_falloff(v.distance(center), r);
        if w > 0.0 {
            avg_pos += v * w;
            avg_n += normals[i] * w;
            w_sum += w;
        }
    }
    if w_sum > 1e-6 {
        avg_pos = avg_pos / w_sum;
        avg_n = avg_n.normalize();
    }

    // Build neighbor table only when Smooth is used
    let neighbors = if brush.kind == SculptBrushKind::Smooth {
        let mut nb = vec![Vec::new(); mesh.vertices.len()];
        for (a, b) in mesh.unique_edges() {
            nb[a].push(b);
            nb[b].push(a);
        }
        nb
    } else {
        Vec::new()
    };

    let original = mesh.vertices.clone();
    let mut affected = 0usize;

    for i in 0..mesh.vertices.len() {
        let v = original[i];
        let dist = v.distance(center);
        let w = smoothstep_falloff(dist, r);
        if w <= 0.0 {
            continue;
        }
        affected += 1;
        let strength = w * brush.strength * sign;

        match brush.kind {
            SculptBrushKind::Clay => {
                mesh.vertices[i] = v + avg_n * strength;
            }
            SculptBrushKind::Inflate => {
                mesh.vertices[i] = v + normals[i] * strength;
            }
            SculptBrushKind::Grab => {
                mesh.vertices[i] = v + drag_delta * (w * brush.strength.clamp(0.1, 1.0));
            }
            SculptBrushKind::Smooth => {
                if !neighbors[i].is_empty() {
                    let mut sum = Vec3::ZERO;
                    for &ni in &neighbors[i] {
                        sum += original[ni];
                    }
                    let avg = sum / (neighbors[i].len() as f32);
                    mesh.vertices[i] = v.lerp(avg, (w * brush.strength).clamp(0.0, 0.85));
                }
            }
            SculptBrushKind::Flatten => {
                let d = (v - avg_pos).dot(avg_n);
                mesh.vertices[i] = v - avg_n * (d * (w * brush.strength).clamp(0.0, 1.0));
            }
            SculptBrushKind::Crease => {
                let to_center = (center - v) * (w * brush.strength * 0.45);
                mesh.vertices[i] = v + to_center - avg_n * (strength * 0.7);
            }
        }
    }
    affected
}
