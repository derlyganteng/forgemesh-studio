//! Film-grade Keyframe Animation Engine:
//! - Per-object Transform Tracks (Position, Rotation, Scale) with Bezier / Linear / Step / Bounce easing.
//! - Film Camera Keyframe Track (dolly, orbit, pan, zoom, FOV).
//! - Timeline transport, Auto-Keying, Onion Skinning frame queries, and Euler-to-Quaternion conversion for glTF 2.0.

use crate::math::Vec3;
use crate::render::OrbitCamera;
use crate::scene::Transform;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Easing {
    Bezier,
    Linear,
    Step,
    Bounce,
}

impl Easing {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bezier => "Bezier",
            Self::Linear => "Linear",
            Self::Step => "Step",
            Self::Bounce => "Bounce",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Bezier => Self::Linear,
            Self::Linear => Self::Step,
            Self::Step => Self::Bounce,
            Self::Bounce => Self::Bezier,
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "linear" => Self::Linear,
            "step" | "hold" => Self::Step,
            "bounce" => Self::Bounce,
            _ => Self::Bezier,
        }
    }

    pub fn eval(self, t: f32) -> f32 {
        self.eval_with_curve(t, DEFAULT_BEZIER_CURVE)
    }

    pub fn eval_with_curve(self, t: f32, curve: [f32; 4]) -> f32 {
        let u = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => u,
            Self::Bezier => eval_cubic_bezier(u, curve),
            Self::Step => if u >= 1.0 { 1.0 } else { 0.0 },
            Self::Bounce => {
                let n1 = 7.5625;
                let d1 = 2.75;
                if u < 1.0 / d1 {
                    n1 * u * u
                } else if u < 2.0 / d1 {
                    let x = u - 1.5 / d1;
                    n1 * x * x + 0.75
                } else if u < 2.5 / d1 {
                    let x = u - 2.25 / d1;
                    n1 * x * x + 0.9375
                } else {
                    let x = u - 2.625 / d1;
                    n1 * x * x + 0.984375
                }
            }
        }
    }
}

/// Standard After Effects / CSS ease-in-out cubic bezier `[x1, y1, x2, y2]`.
pub const DEFAULT_BEZIER_CURVE: [f32; 4] = [0.42, 0.0, 0.58, 1.0];

/// Evaluates a 1D parametric cubic-bezier easing curve `(0,0) -> (x1,y1) -> (x2,y2) -> (1,1)`
/// at normalized time `x in [0, 1]`. Supports overshoot/undershoot (`y1, y2` outside `[0, 1]`).
pub fn eval_cubic_bezier(x: f32, curve: [f32; 4]) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let x1 = curve[0].clamp(0.0, 1.0);
    let y1 = curve[1].clamp(-0.8, 1.8);
    let x2 = curve[2].clamp(0.0, 1.0);
    let y2 = curve[3].clamp(-0.8, 1.8);

    let bx = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * x1 + 3.0 * inv * u * u * x2 + u * u * u
    };
    let dbx = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * x1 + 6.0 * inv * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2)
    };
    let by = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u
    };

    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    let mut u = x;
    for _ in 0..6 {
        let fx = bx(u) - x;
        if fx.abs() < 1e-5 {
            return by(u);
        }
        if fx < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        let d = dbx(u);
        if d.abs() > 1e-5 {
            let next = u - fx / d;
            if next > lo && next < hi {
                u = next;
                continue;
            }
        }
        u = 0.5 * (lo + hi);
    }
    for _ in 0..10 {
        let fx = bx(u) - x;
        if fx.abs() < 1e-5 {
            break;
        }
        if fx < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        u = 0.5 * (lo + hi);
    }
    by(u)
}

#[derive(Debug, Clone)]
pub struct TransformKeyframe {
    pub frame: i32,
    pub position: Vec3,
    pub rotation_deg: Vec3,
    pub scale: Vec3,
    pub easing: Easing,
    pub curve: [f32; 4],
}

#[derive(Debug, Clone, Default)]
pub struct ObjectAnimTrack {
    pub keyframes: Vec<TransformKeyframe>,
}

impl ObjectAnimTrack {
    pub fn insert_or_update(&mut self, frame: i32, tr: &Transform, easing: Easing) {
        if let Some(existing) = self.keyframes.iter_mut().find(|k| k.frame == frame) {
            existing.position = tr.position;
            existing.rotation_deg = tr.rotation_deg;
            existing.scale = tr.scale;
            existing.easing = easing;
        } else {
            self.keyframes.push(TransformKeyframe {
                frame,
                position: tr.position,
                rotation_deg: tr.rotation_deg,
                scale: tr.scale,
                easing,
                curve: DEFAULT_BEZIER_CURVE,
            });
            self.keyframes.sort_by_key(|k| k.frame);
        }
    }

    pub fn set_keyframe_curve(&mut self, frame: i32, easing: Easing, curve: [f32; 4]) -> bool {
        let clamped = [
            curve[0].clamp(0.0, 1.0),
            curve[1].clamp(-0.8, 1.8),
            curve[2].clamp(0.0, 1.0),
            curve[3].clamp(-0.8, 1.8),
        ];
        if let Some(existing) = self.keyframes.iter_mut().find(|k| k.frame == frame) {
            existing.easing = easing;
            existing.curve = clamped;
            true
        } else {
            false
        }
    }

    pub fn set_keyframe_value(&mut self, frame: i32, channel: &str, axis: usize, value: f32) -> bool {
        if let Some(k) = self.keyframes.iter_mut().find(|k| k.frame == frame) {
            let v = match channel {
                "rot" | "rotation" => &mut k.rotation_deg,
                "scale" => &mut k.scale,
                _ => &mut k.position,
            };
            match axis {
                0 => v.x = value,
                1 => v.y = value,
                2 => v.z = value,
                _ => return false,
            }
            true
        } else {
            false
        }
    }

    pub fn remove_at(&mut self, frame: i32) -> bool {
        let before = self.keyframes.len();
        self.keyframes.retain(|k| k.frame != frame);
        self.keyframes.len() < before
    }

    pub fn keyframe_frames(&self) -> Vec<i32> {
        self.keyframes.iter().map(|k| k.frame).collect()
    }

    pub fn prev_key(&self, frame: i32) -> Option<i32> {
        self.keyframes.iter().rev().find(|k| k.frame < frame).map(|k| k.frame)
    }

    pub fn next_key(&self, frame: i32) -> Option<i32> {
        self.keyframes.iter().find(|k| k.frame > frame).map(|k| k.frame)
    }

    pub fn sample(&self, frame: f32) -> Option<Transform> {
        if self.keyframes.is_empty() { return None; }
        if self.keyframes.len() == 1 || frame <= self.keyframes[0].frame as f32 {
            let k = &self.keyframes[0];
            return Some(Transform { position: k.position, rotation_deg: k.rotation_deg, scale: k.scale });
        }
        let last = self.keyframes.last().unwrap();
        if frame >= last.frame as f32 {
            return Some(Transform { position: last.position, rotation_deg: last.rotation_deg, scale: last.scale });
        }
        for w in self.keyframes.windows(2) {
            let a = &w[0];
            let b = &w[1];
            if frame >= a.frame as f32 && frame <= b.frame as f32 {
                let span = (b.frame - a.frame).max(1) as f32;
                let raw_t = (frame - a.frame as f32) / span;
                let t = a.easing.eval_with_curve(raw_t, a.curve);
                return Some(Transform {
                    position: a.position.lerp(b.position, t),
                    rotation_deg: a.rotation_deg.lerp(b.rotation_deg, t),
                    scale: a.scale.lerp(b.scale, t),
                });
            }
        }
        None
    }

    /// Generates a 360-degree film turntable clip across [start, end].
    pub fn preset_turntable(&mut self, base: &Transform, start: i32, end: i32) {
        self.keyframes.clear();
        let mid = (start + end) / 2;
        let mut t0 = base.clone();
        let mut t1 = base.clone(); t1.rotation_deg.y += 180.0;
        let mut t2 = base.clone(); t2.rotation_deg.y += 360.0;
        self.insert_or_update(start, &t0, Easing::Linear);
        self.insert_or_update(mid, &t1, Easing::Linear);
        self.insert_or_update(end, &t2, Easing::Linear);
        let _ = &mut t0;
    }

    /// Generates a squash-and-stretch film bounce animation across [start, end].
    pub fn preset_bounce(&mut self, base: &Transform, start: i32, end: i32) {
        self.keyframes.clear();
        let span = (end - start).max(12);
        let f1 = start + span / 4;
        let f2 = start + span / 2;
        let f3 = start + (span * 3) / 4;

        let mut squash = base.clone();
        squash.scale = Vec3::new(base.scale.x * 1.18, base.scale.y * 0.78, base.scale.z * 1.18);
        let mut apex = base.clone();
        apex.position.y += 1.65;
        apex.rotation_deg.y += 180.0;
        apex.scale = Vec3::new(base.scale.x * 0.88, base.scale.y * 1.15, base.scale.z * 0.88);
        let mut land = base.clone();
        land.rotation_deg.y += 360.0;

        self.insert_or_update(start, base, Easing::Bezier);
        self.insert_or_update(f1, &squash, Easing::Bezier);
        self.insert_or_update(f2, &apex, Easing::Bounce);
        self.insert_or_update(f3, &squash, Easing::Bezier);
        self.insert_or_update(end, &land, Easing::Bezier);
    }

    /// Generates a smooth floating / hovering film motion across [start, end].
    pub fn preset_float(&mut self, base: &Transform, start: i32, end: i32) {
        self.keyframes.clear();
        let mid = (start + end) / 2;
        let mut up = base.clone();
        up.position.y += 0.75;
        up.rotation_deg.z += 12.0;
        up.rotation_deg.y += 45.0;
        self.insert_or_update(start, base, Easing::Bezier);
        self.insert_or_update(mid, &up, Easing::Bezier);
        self.insert_or_update(end, base, Easing::Bezier);
    }
}

#[derive(Debug, Clone)]
pub struct CameraKeyframe {
    pub frame: i32,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance: f32,
    pub target: Vec3,
    pub fov_deg: f32,
    pub easing: Easing,
    pub curve: [f32; 4],
}

#[derive(Debug, Clone, Default)]
pub struct CameraTrack {
    pub keyframes: Vec<CameraKeyframe>,
}

impl CameraTrack {
    pub fn insert_or_update(&mut self, frame: i32, cam: &OrbitCamera, easing: Easing) {
        if let Some(existing) = self.keyframes.iter_mut().find(|k| k.frame == frame) {
            existing.yaw_deg = cam.yaw_deg;
            existing.pitch_deg = cam.pitch_deg;
            existing.distance = cam.distance;
            existing.target = cam.target;
            existing.fov_deg = cam.fov_deg;
            existing.easing = easing;
        } else {
            self.keyframes.push(CameraKeyframe {
                frame,
                yaw_deg: cam.yaw_deg,
                pitch_deg: cam.pitch_deg,
                distance: cam.distance,
                target: cam.target,
                fov_deg: cam.fov_deg,
                easing,
                curve: DEFAULT_BEZIER_CURVE,
            });
            self.keyframes.sort_by_key(|k| k.frame);
        }
    }

    pub fn set_keyframe_curve(&mut self, frame: i32, easing: Easing, curve: [f32; 4]) -> bool {
        let clamped = [
            curve[0].clamp(0.0, 1.0),
            curve[1].clamp(-0.8, 1.8),
            curve[2].clamp(0.0, 1.0),
            curve[3].clamp(-0.8, 1.8),
        ];
        if let Some(existing) = self.keyframes.iter_mut().find(|k| k.frame == frame) {
            existing.easing = easing;
            existing.curve = clamped;
            true
        } else {
            false
        }
    }

    pub fn remove_at(&mut self, frame: i32) -> bool {
        let before = self.keyframes.len();
        self.keyframes.retain(|k| k.frame != frame);
        self.keyframes.len() < before
    }

    pub fn keyframe_frames(&self) -> Vec<i32> {
        self.keyframes.iter().map(|k| k.frame).collect()
    }

    pub fn sample(&self, frame: f32) -> Option<OrbitCamera> {
        if self.keyframes.is_empty() { return None; }
        if self.keyframes.len() == 1 || frame <= self.keyframes[0].frame as f32 {
            let k = &self.keyframes[0];
            return Some(OrbitCamera { yaw_deg: k.yaw_deg, pitch_deg: k.pitch_deg, distance: k.distance, target: k.target, fov_deg: k.fov_deg });
        }
        let last = self.keyframes.last().unwrap();
        if frame >= last.frame as f32 {
            return Some(OrbitCamera { yaw_deg: last.yaw_deg, pitch_deg: last.pitch_deg, distance: last.distance, target: last.target, fov_deg: last.fov_deg });
        }
        for w in self.keyframes.windows(2) {
            let a = &w[0];
            let b = &w[1];
            if frame >= a.frame as f32 && frame <= b.frame as f32 {
                let span = (b.frame - a.frame).max(1) as f32;
                let t = a.easing.eval_with_curve((frame - a.frame as f32) / span, a.curve);
                return Some(OrbitCamera {
                    yaw_deg: a.yaw_deg + (b.yaw_deg - a.yaw_deg) * t,
                    pitch_deg: a.pitch_deg + (b.pitch_deg - a.pitch_deg) * t,
                    distance: a.distance + (b.distance - a.distance) * t,
                    target: a.target.lerp(b.target, t),
                    fov_deg: a.fov_deg + (b.fov_deg - a.fov_deg) * t,
                });
            }
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct TimelineState {
    pub current_frame: f32,
    pub start_frame: i32,
    pub end_frame: i32,
    pub fps: f32,
    pub auto_key: bool,
    pub loop_playback: bool,
    pub onion_skin: bool,
    pub cam_track_enabled: bool,
    pub default_easing: Easing,
    pub camera_track: CameraTrack,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            current_frame: 1.0,
            start_frame: 1,
            end_frame: 120,
            fps: 24.0,
            auto_key: false,
            loop_playback: true,
            onion_skin: false,
            cam_track_enabled: true,
            default_easing: Easing::Bezier,
            camera_track: CameraTrack::default(),
        }
    }
}

/// Converts Euler XYZ degrees (Rz * Ry * Rx) to unit quaternion `[x, y, z, w]` for glTF 2.0.
pub fn euler_deg_to_quat(rot_deg: Vec3) -> [f32; 4] {
    let (sx, cx) = (rot_deg.x.to_radians() * 0.5).sin_cos();
    let (sy, cy) = (rot_deg.y.to_radians() * 0.5).sin_cos();
    let (sz, cz) = (rot_deg.z.to_radians() * 0.5).sin_cos();
    // Matches Mat4::from_euler_deg (Rz * Ry * Rx)
    let w = cx * cy * cz + sx * sy * sz;
    let x = sx * cy * cz - cx * sy * sz;
    let y = cx * sy * cz + sx * cy * sz;
    let z = cx * cy * sz - sx * sy * cz;
    let len = (x * x + y * y + z * z + w * w).sqrt().max(1e-6);
    [x / len, y / len, z / len, w / len]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_bezier_presets_behave_accurately() {
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            let y = eval_cubic_bezier(t, [0.0, 0.0, 1.0, 1.0]);
            assert!((y - t).abs() < 1e-3, "linear mismatch at {}: {}", t, y);
        }
        let mid = eval_cubic_bezier(0.5, DEFAULT_BEZIER_CURVE);
        assert!((mid - 0.5).abs() < 1e-3, "ease midpoint {}", mid);
        let over = eval_cubic_bezier(0.65, [0.34, 1.56, 0.64, 1.0]);
        assert!(over > 1.05, "expected overshoot > 1.05, got {}", over);
    }

    #[test]
    fn track_custom_curve_evaluation() {
        let mut tr = ObjectAnimTrack::default();
        tr.insert_or_update(1, &Transform { position: Vec3::ZERO, rotation_deg: Vec3::ZERO, scale: Vec3::ONE }, Easing::Bezier);
        tr.insert_or_update(11, &Transform { position: Vec3::new(10.0, 0.0, 0.0), rotation_deg: Vec3::ZERO, scale: Vec3::ONE }, Easing::Bezier);
        assert!(tr.set_keyframe_curve(1, Easing::Bezier, [0.16, 1.0, 0.30, 1.0]));
        let s = tr.sample(6.0).unwrap();
        assert!(s.position.x > 8.0, "expected fast ease-out > 8.0, got {}", s.position.x);
    }
}
