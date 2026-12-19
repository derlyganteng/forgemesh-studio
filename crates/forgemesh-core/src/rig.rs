//! Rigging, hierarchical bones, automatic distance skinning, and keyframe animation (LBS).

use crate::math::{Mat4, Vec3};
use crate::mesh::{Mesh, SkinWeight};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_head: Vec3,
    pub rest_tail: Vec3,
    pub local_rotation_deg: Vec3,
}

#[derive(Debug, Clone, Default)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
}

#[derive(Debug, Clone)]
pub struct Keyframe {
    pub time_sec: f32,
    pub bone_rotations_deg: HashMap<usize, Vec3>,
}

#[derive(Debug, Clone)]
pub struct AnimationClip {
    pub name: String,
    pub duration_sec: f32,
    pub keyframes: Vec<Keyframe>,
}

impl Skeleton {
    pub fn new() -> Self {
        Self { bones: Vec::new() }
    }

    pub fn add_bone(&mut self, name: impl Into<String>, parent: Option<usize>, head: Vec3, tail: Vec3) -> usize {
        let id = self.bones.len();
        self.bones.push(Bone {
            name: name.into(),
            parent,
            rest_head: head,
            rest_tail: tail,
            local_rotation_deg: Vec3::ZERO,
        });
        id
    }

    /// Computes world-space deformation matrices (skinning deltas from rest pose) per bone.
    pub fn compute_skin_matrices(&self, rotations_override: Option<&HashMap<usize, Vec3>>) -> Vec<Mat4> {
        let mut mats = vec![Mat4::IDENTITY; self.bones.len()];
        for (i, bone) in self.bones.iter().enumerate() {
            let rot = rotations_override
                .and_then(|m| m.get(&i).copied())
                .unwrap_or(bone.local_rotation_deg);
            // Rotate around bone's rest head
            let pivot = Mat4::translation(bone.rest_head)
                .mul_mat4(Mat4::from_euler_deg(rot))
                .mul_mat4(Mat4::translation(-bone.rest_head));
            mats[i] = if let Some(p) = bone.parent {
                mats[p].mul_mat4(pivot)
            } else {
                pivot
            };
        }
        mats
    }

    /// Automatically assigns up to 4 bone weights per vertex based on inverse distance to bone segments.
    pub fn auto_weight_mesh(&self, mesh: &mut Mesh) {
        if self.bones.is_empty() {
            return;
        }
        mesh.ensure_attributes();
        for (vi, &v) in mesh.vertices.iter().enumerate() {
            let mut scored: Vec<(usize, f32)> = self
                .bones
                .iter()
                .enumerate()
                .map(|(bi, b)| {
                    let d = point_to_segment_dist(v, b.rest_head, b.rest_tail);
                    let w = 1.0 / (d * d + 0.02);
                    (bi, w)
                })
                .collect();
            scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            scored.truncate(4);
            let sum: f32 = scored.iter().map(|(_, w)| *w).sum::<f32>().max(1e-6);
            let mut sw = SkinWeight {
                joints: [0; 4],
                weights: [0.0; 4],
            };
            for (slot, (bi, w)) in scored.into_iter().enumerate() {
                sw.joints[slot] = bi as u16;
                sw.weights[slot] = w / sum;
            }
            mesh.skin[vi] = sw;
        }
    }

    /// Evaluates Linear Blend Skinning (LBS) to produce a posed mesh.
    pub fn deform_mesh(&self, rest_mesh: &Mesh, rotations_override: Option<&HashMap<usize, Vec3>>) -> Mesh {
        if self.bones.is_empty() {
            return rest_mesh.clone();
        }
        let mats = self.compute_skin_matrices(rotations_override);
        let mut posed = rest_mesh.clone();
        posed.ensure_attributes();
        for (vi, &v) in rest_mesh.vertices.iter().enumerate() {
            let sw = rest_mesh.skin[vi];
            let mut acc = Vec3::ZERO;
            let mut total_w = 0.0;
            for k in 0..4 {
                let w = sw.weights[k];
                let bi = sw.joints[k] as usize;
                if w > 0.0 && bi < mats.len() {
                    acc += mats[bi].transform_point(v) * w;
                    total_w += w;
                }
            }
            posed.vertices[vi] = if total_w > 1e-6 { acc / total_w } else { v };
        }
        posed
    }


    /// Analytical Law-of-Cosines 2-Bone IK Solver: solves parent + child bone
    /// rotations so `tip_idx`'s tail reaches `target_local` cleanly.
    pub fn solve_2bone_ik(&mut self, tip_idx: usize, target_local: Vec3) -> bool {
        let Some(child) = self.bones.get(tip_idx).cloned() else { return false; };
        let Some(parent_idx) = child.parent else {
            // Single-bone aim fallback
            let dir = (target_local - child.rest_head).normalize();
            let yaw = dir.x.atan2(dir.z).to_degrees();
            let pitch = (-dir.y).asin().to_degrees();
            self.bones[tip_idx].local_rotation_deg = Vec3::new(pitch.clamp(-85.0, 85.0), yaw, 0.0);
            return true;
        };
        let parent = self.bones[parent_idx].clone();
        let l1 = (parent.rest_tail - parent.rest_head).length().max(1e-4);
        let l2 = (child.rest_tail - child.rest_head).length().max(1e-4);
        let to_target = target_local - parent.rest_head;
        let dist = to_target.length().clamp((l1 - l2).abs() + 1e-3, (l1 + l2) - 1e-3);

        // Law of cosines for root offset angle and knee/elbow bend angle
        let cos_a = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
        let cos_b = ((l1 * l1 + l2 * l2 - dist * dist) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
        let ang_a = cos_a.acos().to_degrees();
        let bend_b = (180.0 - cos_b.acos().to_degrees()).clamp(0.0, 145.0);

        let dir = to_target.normalize();
        let rest_dir = (parent.rest_tail - parent.rest_head).normalize();
        let target_pitch = dir.z.atan2(dir.y).to_degrees() - rest_dir.z.atan2(rest_dir.y).to_degrees();
        let target_roll = (-dir.x).atan2(dir.y).to_degrees() - (-rest_dir.x).atan2(rest_dir.y).to_degrees();

        self.bones[parent_idx].local_rotation_deg = Vec3::new(
            (target_pitch - ang_a).clamp(-135.0, 135.0),
            0.0,
            target_roll.clamp(-90.0, 90.0),
        );
        self.bones[tip_idx].local_rotation_deg = Vec3::new(bend_b, 0.0, 0.0);
        true
    }

    pub fn has_active_pose(&self) -> bool {
        self.bones.iter().any(|b| {
            b.local_rotation_deg.x.abs() > 1e-3
                || b.local_rotation_deg.y.abs() > 1e-3
                || b.local_rotation_deg.z.abs() > 1e-3
        })
    }

    pub fn reset_pose(&mut self) {
        for b in &mut self.bones {
            b.local_rotation_deg = Vec3::ZERO;
        }
    }

    /// Computes posed local-space (head, tail) endpoints for every bone.
    pub fn posed_segments(&self, rotations_override: Option<&HashMap<usize, Vec3>>) -> Vec<(Vec3, Vec3)> {
        let mats = self.compute_skin_matrices(rotations_override);
        self.bones
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let m = mats[i];
                (m.transform_point(b.rest_head), m.transform_point(b.rest_tail))
            })
            .collect()
    }

    /// Extrudes a child bone from `parent_idx`'s tail. If `offset` is near zero, extends along parent direction.
    pub fn extrude_bone(&mut self, parent_idx: usize, offset: Vec3) -> Option<usize> {
        let p = self.bones.get(parent_idx)?.clone();
        let dir = p.rest_tail - p.rest_head;
        let len = dir.length().max(0.5);
        let delta = if offset.length_sq() > 1e-5 {
            offset
        } else if dir.length_sq() > 1e-5 {
            dir.normalize() * (len * 0.85)
        } else {
            Vec3::new(0.0, 0.75, 0.0)
        };
        let name = format!("Bone_{}", self.bones.len() + 1);
        Some(self.add_bone(name, Some(parent_idx), p.rest_tail, p.rest_tail + delta))
    }

    /// Subdivides bone `idx` at its midpoint, re-parenting existing children to the new second half.
    pub fn subdivide_bone(&mut self, idx: usize) -> Option<usize> {
        if idx >= self.bones.len() {
            return None;
        }
        let orig_head = self.bones[idx].rest_head;
        let orig_tail = self.bones[idx].rest_tail;
        let mid = (orig_head + orig_tail) * 0.5;
        let orig_name = self.bones[idx].name.clone();
        self.bones[idx].rest_tail = mid;

        let new_idx = self.bones.len();
        self.bones.push(Bone {
            name: format!("{}_Sub", orig_name),
            parent: Some(idx),
            rest_head: mid,
            rest_tail: orig_tail,
            local_rotation_deg: Vec3::ZERO,
        });
        for i in 0..new_idx {
            if self.bones[i].parent == Some(idx) {
                self.bones[i].parent = Some(new_idx);
            }
        }
        Some(new_idx)
    }

    /// Mirrors bone `idx` across X = 0.
    pub fn mirror_x_bone(&mut self, idx: usize) -> Option<usize> {
        let b = self.bones.get(idx)?.clone();
        let mh = Vec3::new(-b.rest_head.x, b.rest_head.y, b.rest_head.z);
        let mt = Vec3::new(-b.rest_tail.x, b.rest_tail.y, b.rest_tail.z);
        let name = if b.name.ends_with(".L") {
            format!("{}.R", &b.name[..b.name.len() - 2])
        } else if b.name.ends_with(".R") {
            format!("{}.L", &b.name[..b.name.len() - 2])
        } else {
            format!("{}.R", b.name)
        };
        Some(self.add_bone(name, b.parent, mh, mt))
    }

    /// Deletes bone `idx` and cleanly re-parents children to its parent.
    pub fn delete_bone(&mut self, idx: usize) -> bool {
        if idx >= self.bones.len() {
            return false;
        }
        let removed_parent = self.bones[idx].parent;
        self.bones.remove(idx);
        for b in &mut self.bones {
            if let Some(p) = b.parent {
                if p == idx {
                    b.parent = removed_parent.map(|rp| if rp > idx { rp - 1 } else { rp });
                } else if p > idx {
                    b.parent = Some(p - 1);
                }
            }
        }
        true
    }

    /// Builds a clean 10-bone Humanoid armature fitted to a mesh's bounding box.
    pub fn build_humanoid_for_bounds(min: Vec3, max: Vec3) -> Self {
        let mut skel = Self::new();
        let c = (min + max) * 0.5;
        let h = (max.y - min.y).max(1.2);
        let w = (max.x - min.x).max(0.8);
        let base_y = min.y;

        let pelvis = skel.add_bone("Pelvis", None, Vec3::new(c.x, base_y + h * 0.42, c.z), Vec3::new(c.x, base_y + h * 0.56, c.z));
        let spine = skel.add_bone("Spine", Some(pelvis), Vec3::new(c.x, base_y + h * 0.56, c.z), Vec3::new(c.x, base_y + h * 0.78, c.z));
        let _head = skel.add_bone("Head", Some(spine), Vec3::new(c.x, base_y + h * 0.78, c.z), Vec3::new(c.x, base_y + h * 0.98, c.z));

        let sh_y = base_y + h * 0.74;
        let arm_l = skel.add_bone("Arm.L", Some(spine), Vec3::new(c.x + w * 0.18, sh_y, c.z), Vec3::new(c.x + w * 0.48, sh_y - h * 0.08, c.z));
        let _fore_l = skel.add_bone("Forearm.L", Some(arm_l), Vec3::new(c.x + w * 0.48, sh_y - h * 0.08, c.z), Vec3::new(c.x + w * 0.72, sh_y - h * 0.22, c.z));

        let arm_r = skel.add_bone("Arm.R", Some(spine), Vec3::new(c.x - w * 0.18, sh_y, c.z), Vec3::new(c.x - w * 0.48, sh_y - h * 0.08, c.z));
        let _fore_r = skel.add_bone("Forearm.R", Some(arm_r), Vec3::new(c.x - w * 0.48, sh_y - h * 0.08, c.z), Vec3::new(c.x - w * 0.72, sh_y - h * 0.22, c.z));

        let hip_y = base_y + h * 0.42;
        let leg_l = skel.add_bone("Leg.L", Some(pelvis), Vec3::new(c.x + w * 0.16, hip_y, c.z), Vec3::new(c.x + w * 0.18, base_y + h * 0.20, c.z));
        let _shin_l = skel.add_bone("Shin.L", Some(leg_l), Vec3::new(c.x + w * 0.18, base_y + h * 0.20, c.z), Vec3::new(c.x + w * 0.18, base_y, c.z));

        let leg_r = skel.add_bone("Leg.R", Some(pelvis), Vec3::new(c.x - w * 0.16, hip_y, c.z), Vec3::new(c.x - w * 0.18, base_y + h * 0.20, c.z));
        let _shin_r = skel.add_bone("Shin.R", Some(leg_r), Vec3::new(c.x - w * 0.18, base_y + h * 0.20, c.z), Vec3::new(c.x - w * 0.18, base_y, c.z));
        skel
    }
}

impl AnimationClip {
    pub fn new(name: impl Into<String>, duration_sec: f32) -> Self {
        Self {
            name: name.into(),
            duration_sec: duration_sec.max(0.1),
            keyframes: Vec::new(),
        }
    }

    pub fn set_keyframe(&mut self, time_sec: f32, bone_idx: usize, rot_deg: Vec3) {
        if let Some(kf) = self.keyframes.iter_mut().find(|k| (k.time_sec - time_sec).abs() < 1e-4) {
            kf.bone_rotations_deg.insert(bone_idx, rot_deg);
        } else {
            let mut map = HashMap::new();
            map.insert(bone_idx, rot_deg);
            self.keyframes.push(Keyframe {
                time_sec,
                bone_rotations_deg: map,
            });
            self.keyframes.sort_by(|a, b| a.time_sec.partial_cmp(&b.time_sec).unwrap_or(std::cmp::Ordering::Equal));
        }
    }

    /// Samples interpolated bone Euler rotations at `time_sec`.
    pub fn sample(&self, time_sec: f32, bone_count: usize) -> HashMap<usize, Vec3> {
        let mut out = HashMap::new();
        if self.keyframes.is_empty() {
            return out;
        }
        let t = time_sec.rem_euclid(self.duration_sec);
        let mut prev = &self.keyframes[0];
        let mut next = &self.keyframes[0];
        for kf in &self.keyframes {
            if kf.time_sec <= t {
                prev = kf;
            }
            if kf.time_sec >= t {
                next = kf;
                break;
            }
        }
        let span = (next.time_sec - prev.time_sec).abs();
        let alpha = if span > 1e-5 { ((t - prev.time_sec) / span).clamp(0.0, 1.0) } else { 0.0 };
        for bi in 0..bone_count {
            let a = prev.bone_rotations_deg.get(&bi).copied().unwrap_or(Vec3::ZERO);
            let b = next.bone_rotations_deg.get(&bi).copied().unwrap_or(a);
            out.insert(bi, a.lerp(b, alpha));
        }
        out
    }
}

fn point_to_segment_dist(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-8 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}
