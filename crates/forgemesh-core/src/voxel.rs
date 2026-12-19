//! Voxel & Roblox/LEGO Stud modeling engine with hidden-face culling and optional top studs.

use crate::math::{Color, Vec3};
use crate::mesh::Mesh;
use crate::poly_ops;
use crate::primitives;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoxelCell {
    pub color: Color,
    pub stud: bool,
}

#[derive(Debug, Clone, Default)]
pub struct VoxelGrid {
    pub voxel_size: f32,
    pub cells: HashMap<(i32, i32, i32), VoxelCell>,
}

impl VoxelGrid {
    pub fn new(voxel_size: f32) -> Self {
        Self {
            voxel_size: voxel_size.max(0.05),
            cells: HashMap::new(),
        }
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, color: Color, stud: bool) {
        self.cells.insert((x, y, z), VoxelCell { color, stud });
    }

    pub fn remove(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.cells.remove(&(x, y, z)).is_some()
    }

    pub fn paint(&mut self, x: i32, y: i32, z: i32, color: Color) -> bool {
        if let Some(cell) = self.cells.get_mut(&(x, y, z)) {
            cell.color = color;
            true
        } else {
            false
        }
    }

    pub fn fill_box(&mut self, min: (i32, i32, i32), max: (i32, i32, i32), color: Color, stud: bool) {
        for x in min.0..=max.0 {
            for y in min.1..=max.1 {
                for z in min.2..=max.2 {
                    self.set(x, y, z, color, stud);
                }
            }
        }
    }

    /// Compiles the sparse voxel grid into a face-culled polygon mesh with per-voxel vertex colors
    /// and cylindrical studs on exposed top faces when `cell.stud == true`.
    pub fn to_mesh(&self) -> Mesh {
        let s = self.voxel_size;
        let mut verts = Vec::new();
        let mut colors = Vec::new();
        let mut faces = Vec::new();

        let dirs: [((i32, i32, i32), [[f32; 3]; 4]); 6] = [
            (( 1,  0,  0), [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]]),
            ((-1,  0,  0), [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]]),
            (( 0,  1,  0), [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]),
            (( 0, -1,  0), [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]]),
            (( 0,  0,  1), [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
            (( 0,  0, -1), [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]),
        ];

        let mut stud_meshes = Vec::new();

        for (&(x, y, z), &cell) in &self.cells {
            let base = Vec3::new(x as f32 * s, y as f32 * s, z as f32 * s);
            for (d, quad) in &dirs {
                let nb = (x + d.0, y + d.1, z + d.2);
                if !self.cells.contains_key(&nb) {
                    let start = verts.len();
                    for c in quad {
                        verts.push(base + Vec3::new(c[0] * s, c[1] * s, c[2] * s));
                        colors.push(cell.color);
                    }
                    faces.push(vec![start, start + 1, start + 2, start + 3]);
                }
            }
            if cell.stud && !self.cells.contains_key(&(x, y + 1, z)) {
                let stud_r = s * 0.28;
                let stud_h = s * 0.22;
                let mut stud = primitives::cylinder(stud_r, stud_r, stud_h, 10);
                poly_ops::translate(&mut stud, base + Vec3::new(s * 0.5, s + stud_h * 0.5, s * 0.5));
                stud.set_uniform_color(cell.color);
                stud_meshes.push(stud);
            }
        }

        let mut mesh = Mesh::new(verts, faces);
        mesh.colors = colors;
        for stud in &stud_meshes {
            mesh = poly_ops::merge(&mesh, stud);
        }
        mesh
    }
}
