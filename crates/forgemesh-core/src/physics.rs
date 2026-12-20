//! Blender-style Pure-Rust Rigid Body Physics Engine (zero external dependencies):
//! - Per-object Rigid Body types: None, Active (dynamic), Passive (static collider).
//! - Collision shapes: Auto, Box, Sphere, Capsule (auto-fitted from mesh bounds).
//! - Multi-substep impulse & Baumgarte depenetration solver:
//!   - Infinite ground plane (`y = floor_y`) with bounce, friction, rolling torque & settling.
//!   - Pairwise Sphere-Sphere, Sphere-Box, and Box-Box (SAT) collisions with off-center tumble.
//! - Snapshot / Reset to initial pose + Blender-style Bake to Keyframes.
//! - Built-in 1-tap physics demo scenes (Tower Smash & Bouncy Ramp).

use crate::anim::Easing;
use crate::math::{Color, Vec3};
use crate::primitives;
use crate::scene::{Scene, SceneObject, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RigidBodyType {
    None,
    Active,
    Passive,
}

impl RigidBodyType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Active => "Active",
            Self::Passive => "Passive",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "active" | "dynamic" => Self::Active,
            "passive" | "static" | "collider" => Self::Passive,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColliderShape {
    Auto,
    Box,
    Sphere,
    Capsule,
}

impl ColliderShape {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Box => "Box",
            Self::Sphere => "Sphere",
            Self::Capsule => "Capsule",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "box" | "cube" => Self::Box,
            "sphere" | "ball" => Self::Sphere,
            "capsule" | "cylinder" => Self::Capsule,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RigidBodyProps {
    pub body_type: RigidBodyType,
    pub shape: ColliderShape,
    pub mass: f32,
    pub bounciness: f32,
    pub friction: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub initial_velocity: Vec3,
    pub velocity: Vec3,
    pub angular_velocity: Vec3, // deg/sec around X, Y, Z
}

impl Default for RigidBodyProps {
    fn default() -> Self {
        Self {
            body_type: RigidBodyType::None,
            shape: ColliderShape::Auto,
            mass: 1.0,
            bounciness: 0.35,
            friction: 0.50,
            linear_damping: 0.03,
            angular_damping: 0.08,
            initial_velocity: Vec3::ZERO,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PhysicsWorld {
    pub enabled: bool,
    pub gravity: Vec3,
    pub floor_enabled: bool,
    pub floor_y: f32,
    pub substeps: u32,
    pub sim_running: bool,
    pub initial_transforms: Vec<(u64, Transform)>,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self {
            enabled: true,
            gravity: Vec3::new(0.0, -9.81, 0.0),
            floor_enabled: true,
            floor_y: 0.0,
            substeps: 4,
            sim_running: false,
            initial_transforms: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct BodyProxy {
    obj_idx: usize,
    is_active: bool,
    is_sphere: bool,
    inv_mass: f32,
    restitution: f32,
    friction: f32,
    center: Vec3,
    half: Vec3,
    radius: f32,
}

fn compute_local_bounds(obj: &SceneObject) -> (Vec3, Vec3) {
    if obj.mesh.vertices.is_empty() {
        let s = Vec3::new(
            obj.transform.scale.x.abs().max(0.25) * 0.5,
            obj.transform.scale.y.abs().max(0.25) * 0.5,
            obj.transform.scale.z.abs().max(0.25) * 0.5,
        );
        return (Vec3::ZERO, s);
    }
    let m = obj.transform.matrix();
    let mut min_v = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
    let mut max_v = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &v in &obj.mesh.vertices {
        let wp = m.transform_point(v);
        if wp.x < min_v.x { min_v.x = wp.x; }
        if wp.y < min_v.y { min_v.y = wp.y; }
        if wp.z < min_v.z { min_v.z = wp.z; }
        if wp.x > max_v.x { max_v.x = wp.x; }
        if wp.y > max_v.y { max_v.y = wp.y; }
        if wp.z > max_v.z { max_v.z = wp.z; }
    }
    let world_center = (min_v + max_v) * 0.5;
    let half = Vec3::new(
        ((max_v.x - min_v.x) * 0.5).max(0.05),
        ((max_v.y - min_v.y) * 0.5).max(0.05),
        ((max_v.z - min_v.z) * 0.5).max(0.05),
    );
    (world_center - obj.transform.position, half)
}

fn resolve_is_sphere(obj: &SceneObject, half: Vec3) -> bool {
    match obj.physics.shape {
        ColliderShape::Sphere => true,
        ColliderShape::Box => false,
        ColliderShape::Capsule => true,
        ColliderShape::Auto => {
            let lname = obj.name.to_ascii_lowercase();
            if lname.contains("sphere") || lname.contains("ball") || lname.contains("ico") {
                return true;
            }
            let aspect = half.x.max(half.y).max(half.z) / half.x.min(half.y).min(half.z).max(1e-4);
            obj.mesh.vertices.len() >= 32 && aspect < 1.15 && lname.contains("orb")
        }
    }
}

pub fn snapshot_initial_poses(scene: &mut Scene) {
    scene.physics.initial_transforms.clear();
    for obj in &mut scene.objects {
        if obj.physics.body_type != RigidBodyType::None {
            scene.physics.initial_transforms.push((obj.id, obj.transform.clone()));
            obj.physics.velocity = obj.physics.initial_velocity;
            obj.physics.angular_velocity = Vec3::ZERO;
        }
    }
    scene.physics.sim_running = true;
}

pub fn reset_physics(scene: &mut Scene) -> bool {
    let mut restored = false;
    if !scene.physics.initial_transforms.is_empty() {
        let snaps = scene.physics.initial_transforms.clone();
        for (id, tr) in snaps {
            if let Some(obj) = scene.objects.iter_mut().find(|o| o.id == id) {
                obj.transform = tr;
                obj.physics.velocity = obj.physics.initial_velocity;
                obj.physics.angular_velocity = Vec3::ZERO;
                restored = true;
            }
        }
    } else {
        for obj in &mut scene.objects {
            if obj.physics.body_type != RigidBodyType::None {
                obj.physics.velocity = obj.physics.initial_velocity;
                obj.physics.angular_velocity = Vec3::ZERO;
            }
        }
    }
    scene.physics.sim_running = false;
    scene.sync_lights_from_objects();
    restored
}

pub fn active_body_count(scene: &Scene) -> usize {
    scene.objects.iter().filter(|o| o.visible && o.physics.body_type == RigidBodyType::Active).count()
}

pub fn step_scene_physics(scene: &mut Scene, dt: f32) -> bool {
    let dt = dt.clamp(0.001, 0.05);
    if active_body_count(scene) == 0 {
        return false;
    }
    if !scene.physics.sim_running {
        snapshot_initial_poses(scene);
    }

    let substeps = scene.physics.substeps.clamp(1, 12);
    let sub_dt = dt / substeps as f32;
    let gravity = scene.physics.gravity;
    let floor_enabled = scene.physics.floor_enabled;
    let floor_y = scene.physics.floor_y;

    for _ in 0..substeps {
        for obj in &mut scene.objects {
            if !obj.visible || obj.physics.body_type != RigidBodyType::Active {
                continue;
            }
            let lin_damp = (1.0 - obj.physics.linear_damping.clamp(0.0, 0.9) * sub_dt).clamp(0.0, 1.0);
            let ang_damp = (1.0 - obj.physics.angular_damping.clamp(0.0, 0.9) * sub_dt).clamp(0.0, 1.0);

            obj.physics.velocity += gravity * sub_dt;
            obj.physics.velocity = obj.physics.velocity * lin_damp;
            obj.physics.angular_velocity = obj.physics.angular_velocity * ang_damp;

            obj.transform.position += obj.physics.velocity * sub_dt;
            obj.transform.rotation_deg += obj.physics.angular_velocity * sub_dt;
        }

        let mut proxies: Vec<BodyProxy> = Vec::with_capacity(scene.objects.len());
        for (idx, obj) in scene.objects.iter().enumerate() {
            if !obj.visible || obj.physics.body_type == RigidBodyType::None {
                continue;
            }
            let (offset, half) = compute_local_bounds(obj);
            let is_active = obj.physics.body_type == RigidBodyType::Active;
            let is_sphere = resolve_is_sphere(obj, half);
            let radius = (half.x + half.y + half.z) / 3.0;
            proxies.push(BodyProxy {
                obj_idx: idx,
                is_active,
                is_sphere,
                inv_mass: if is_active { 1.0 / obj.physics.mass.max(0.05) } else { 0.0 },
                restitution: obj.physics.bounciness.clamp(0.0, 1.0),
                friction: obj.physics.friction.clamp(0.0, 1.0),
                center: obj.transform.position + offset,
                half,
                radius: radius.max(0.05),
            });
        }

        if floor_enabled {
            for p in &mut proxies {
                if !p.is_active { continue; }
                let bottom_ext = if p.is_sphere { p.radius } else { p.half.y };
                let bottom_y = p.center.y - bottom_ext;
                if bottom_y < floor_y {
                    let pen = floor_y - bottom_y;
                    let obj = &mut scene.objects[p.obj_idx];
                    obj.transform.position.y += pen;
                    p.center.y += pen;

                    let vy = obj.physics.velocity.y;
                    if vy < 0.0 {
                        let e = if vy.abs() < 0.45 { 0.0 } else { p.restitution };
                        obj.physics.velocity.y = -vy * e;

                        let horiz = Vec3::new(obj.physics.velocity.x, 0.0, obj.physics.velocity.z);
                        let h_speed = horiz.length();
                        if h_speed > 1e-4 {
                            let fric_drop = (p.friction * (1.0 + e) * vy.abs() + p.friction * 4.5 * sub_dt).min(h_speed);
                            let scale = (h_speed - fric_drop) / h_speed;
                            obj.physics.velocity.x *= scale;
                            obj.physics.velocity.z *= scale;

                            if p.is_sphere {
                                let rad = p.radius.max(0.1);
                                obj.physics.angular_velocity.z = -(obj.physics.velocity.x / rad).to_degrees();
                                obj.physics.angular_velocity.x = (obj.physics.velocity.z / rad).to_degrees();
                            } else {
                                obj.physics.angular_velocity = obj.physics.angular_velocity * (1.0 - p.friction * 0.45).clamp(0.1, 1.0);
                            }
                        } else {
                            obj.physics.velocity.x = 0.0;
                            obj.physics.velocity.z = 0.0;
                            obj.physics.angular_velocity = obj.physics.angular_velocity * 0.80;
                        }
                    }
                    if obj.physics.velocity.length() < 0.03 {
                        obj.physics.velocity = Vec3::ZERO;
                    }
                    if obj.physics.angular_velocity.length() < 1.5 {
                        obj.physics.angular_velocity = Vec3::ZERO;
                    }
                }
            }
        }

        let n = proxies.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let a = proxies[i];
                let b = proxies[j];
                if !a.is_active && !b.is_active { continue; }
                let inv_sum = a.inv_mass + b.inv_mass;
                if inv_sum <= 1e-6 { continue; }

                let contact = collide_proxies(&a, &b);
                if let Some((normal, pen, contact_pt)) = contact {
                    let slop = 0.002;
                    let corr_mag = ((pen - slop).max(0.0) / inv_sum) * 0.82;
                    let corr = normal * corr_mag;

                    if a.is_active {
                        let d = corr * a.inv_mass;
                        scene.objects[a.obj_idx].transform.position -= d;
                        proxies[i].center -= d;
                    }
                    if b.is_active {
                        let d = corr * b.inv_mass;
                        scene.objects[b.obj_idx].transform.position += d;
                        proxies[j].center += d;
                    }

                    let va = scene.objects[a.obj_idx].physics.velocity;
                    let vb = scene.objects[b.obj_idx].physics.velocity;
                    let rv = vb - va;
                    let vel_along_n = rv.dot(normal);

                    if vel_along_n < 0.0 {
                        let e = if vel_along_n.abs() < 0.35 {
                            0.0
                        } else {
                            a.restitution.max(b.restitution)
                        };
                        let j_imp = -(1.0 + e) * vel_along_n / inv_sum;
                        let impulse = normal * j_imp;

                        if a.is_active {
                            scene.objects[a.obj_idx].physics.velocity -= impulse * a.inv_mass;
                        }
                        if b.is_active {
                            scene.objects[b.obj_idx].physics.velocity += impulse * b.inv_mass;
                        }

                        let rv_after = scene.objects[b.obj_idx].physics.velocity
                            - scene.objects[a.obj_idx].physics.velocity;
                        let tang = rv_after - normal * rv_after.dot(normal);
                        let t_len = tang.length();
                        if t_len > 1e-4 {
                            let t_dir = tang * (1.0 / t_len);
                            let mu = (a.friction * b.friction).sqrt();
                            let jt = (-rv_after.dot(t_dir) / inv_sum).clamp(-j_imp * mu, j_imp * mu);
                            let f_imp = t_dir * jt;
                            if a.is_active {
                                scene.objects[a.obj_idx].physics.velocity -= f_imp * a.inv_mass;
                            }
                            if b.is_active {
                                scene.objects[b.obj_idx].physics.velocity += f_imp * b.inv_mass;
                            }
                        }

                        let torque_scale = 26.0;
                        if a.is_active {
                            let ra = contact_pt - proxies[i].center;
                            let ang = ra.cross(-impulse) * (a.inv_mass * torque_scale);
                            scene.objects[a.obj_idx].physics.angular_velocity += ang;
                        }
                        if b.is_active {
                            let rb = contact_pt - proxies[j].center;
                            let ang = rb.cross(impulse) * (b.inv_mass * torque_scale);
                            scene.objects[b.obj_idx].physics.angular_velocity += ang;
                        }
                    }
                }
            }
        }
    }

    scene.sync_lights_from_objects();
    true
}

fn collide_proxies(a: &BodyProxy, b: &BodyProxy) -> Option<(Vec3, f32, Vec3)> {
    if a.is_sphere && b.is_sphere {
        let delta = b.center - a.center;
        let dist_sq = delta.dot(delta);
        let r_sum = a.radius + b.radius;
        if dist_sq >= r_sum * r_sum {
            return None;
        }
        let dist = dist_sq.sqrt();
        let normal = if dist > 1e-5 { delta * (1.0 / dist) } else { Vec3::Y };
        let pen = r_sum - dist;
        let pt = a.center + normal * a.radius;
        return Some((normal, pen, pt));
    }

    if a.is_sphere && !b.is_sphere {
        return sphere_vs_box(a, b, false);
    }
    if !a.is_sphere && b.is_sphere {
        return sphere_vs_box(b, a, true);
    }

    let delta = b.center - a.center;
    let ox = (a.half.x + b.half.x) - delta.x.abs();
    if ox <= 0.0 { return None; }
    let oy = (a.half.y + b.half.y) - delta.y.abs();
    if oy <= 0.0 { return None; }
    let oz = (a.half.z + b.half.z) - delta.z.abs();
    if oz <= 0.0 { return None; }

    let (normal, pen) = if oy <= ox && oy <= oz {
        (Vec3::new(0.0, if delta.y >= 0.0 { 1.0 } else { -1.0 }, 0.0), oy)
    } else if ox <= oz {
        (Vec3::new(if delta.x >= 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0), ox)
    } else {
        (Vec3::new(0.0, 0.0, if delta.z >= 0.0 { 1.0 } else { -1.0 }), oz)
    };
    let pt = (a.center + b.center) * 0.5;
    Some((normal, pen, pt))
}

fn sphere_vs_box(s: &BodyProxy, bx: &BodyProxy, flip: bool) -> Option<(Vec3, f32, Vec3)> {
    let min_b = bx.center - bx.half;
    let max_b = bx.center + bx.half;
    let closest = Vec3::new(
        s.center.x.clamp(min_b.x, max_b.x),
        s.center.y.clamp(min_b.y, max_b.y),
        s.center.z.clamp(min_b.z, max_b.z),
    );
    let delta = closest - s.center;
    let dist_sq = delta.dot(delta);
    if dist_sq >= s.radius * s.radius {
        return None;
    }
    let dist = dist_sq.sqrt();
    let mut normal = if dist > 1e-5 {
        delta * (1.0 / dist)
    } else {
        let d = s.center - bx.center;
        let px = bx.half.x - d.x.abs();
        let py = bx.half.y - d.y.abs();
        let pz = bx.half.z - d.z.abs();
        if py <= px && py <= pz {
            Vec3::new(0.0, if d.y >= 0.0 { -1.0 } else { 1.0 }, 0.0)
        } else if px <= pz {
            Vec3::new(if d.x >= 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 0.0, if d.z >= 0.0 { -1.0 } else { 1.0 })
        }
    };
    let pen = s.radius - dist;
    if flip {
        normal = -normal;
    }
    Some((normal, pen, closest))
}

pub fn bake_physics_to_keyframes(scene: &mut Scene, start_frame: i32, end_frame: i32) -> usize {
    if active_body_count(scene) == 0 {
        return 0;
    }
    reset_physics(scene);
    snapshot_initial_poses(scene);

    let start = start_frame.min(end_frame);
    let end = end_frame.max(start_frame);
    let fps = scene.timeline.fps.max(1.0);
    let dt = 1.0 / fps;
    let step_stride = if (end - start) > 90 { 2 } else { 1 };

    for obj in &mut scene.objects {
        if obj.visible && obj.physics.body_type == RigidBodyType::Active {
            obj.anim_track.keyframes.clear();
        }
    }

    let mut baked_keys = 0usize;
    for f in start..=end {
        if f > start {
            step_scene_physics(scene, dt);
        }
        if (f - start) % step_stride == 0 || f == end {
            for obj in &mut scene.objects {
                if obj.visible && obj.physics.body_type == RigidBodyType::Active {
                    let tr = obj.transform.clone();
                    obj.anim_track.insert_or_update(f, &tr, Easing::Linear);
                    baked_keys += 1;
                }
            }
        }
    }

    reset_physics(scene);
    baked_keys
}

fn next_obj_id(scene: &mut Scene) -> u64 {
    let id = scene.next_id;
    scene.next_id += 1;
    id
}

pub fn spawn_tower_demo(scene: &mut Scene) {
    scene.push_undo("Physics Tower Demo");
    scene.objects.clear();
    scene.selected_ids.clear();
    scene.selected_id = None;
    scene.physics = PhysicsWorld::default();

    let mut floor = SceneObject::new(next_obj_id(scene), "Phys_Floor", primitives::cube(1.0));
    floor.transform.scale = Vec3::new(14.0, 0.4, 14.0);
    floor.transform.position = Vec3::new(0.0, -0.2, 0.0);
    floor.material.base_color = Color::rgb(0.24, 0.27, 0.32);
    floor.material.roughness = 0.78;
    floor.physics.body_type = RigidBodyType::Passive;
    floor.physics.shape = ColliderShape::Box;
    floor.physics.friction = 0.65;
    scene.objects.push(floor);

    let colors = [
        Color::rgb(0.92, 0.38, 0.32),
        Color::rgb(0.95, 0.72, 0.28),
        Color::rgb(0.28, 0.78, 0.56),
        Color::rgb(0.32, 0.64, 0.96),
    ];
    let mut ci = 0usize;
    for row in 0..3 {
        let count = 3 - row;
        let y = 0.52 + row as f32 * 1.04;
        for col in 0..count {
            let x = (col as f32 - (count - 1) as f32 * 0.5) * 1.08;
            let mut b = SceneObject::new(
                next_obj_id(scene),
                format!("Block_{}_{}", row + 1, col + 1),
                primitives::cube(1.0),
            );
            b.transform.position = Vec3::new(x, y, 0.0);
            b.material.base_color = colors[ci % colors.len()];
            b.material.roughness = 0.42;
            b.physics.body_type = RigidBodyType::Active;
            b.physics.shape = ColliderShape::Box;
            b.physics.mass = 1.0;
            b.physics.bounciness = 0.25;
            b.physics.friction = 0.60;
            scene.objects.push(b);
            ci += 1;
        }
    }

    let mut ball = SceneObject::new(next_obj_id(scene), "Wrecking_Sphere", primitives::uv_sphere(0.65, 16, 12));
    ball.transform.position = Vec3::new(0.0, 1.4, 5.0);
    ball.material.base_color = Color::rgb(0.86, 0.88, 0.94);
    ball.material.metallic = 0.88;
    ball.material.roughness = 0.22;
    ball.smooth_shaded = true;
    ball.physics.body_type = RigidBodyType::Active;
    ball.physics.shape = ColliderShape::Sphere;
    ball.physics.mass = 4.5;
    ball.physics.bounciness = 0.45;
    ball.physics.initial_velocity = Vec3::new(0.0, 1.2, -9.5);
    ball.physics.velocity = ball.physics.initial_velocity;
    let ball_id = ball.id;
    scene.objects.push(ball);
    scene.select_single(ball_id);
    snapshot_initial_poses(scene);
}

pub fn spawn_bounce_demo(scene: &mut Scene) {
    scene.push_undo("Physics Bounce Demo");
    scene.objects.clear();
    scene.selected_ids.clear();
    scene.selected_id = None;
    scene.physics = PhysicsWorld::default();

    let mut floor = SceneObject::new(next_obj_id(scene), "Bounce_Floor", primitives::cube(1.0));
    floor.transform.scale = Vec3::new(12.0, 0.4, 12.0);
    floor.transform.position = Vec3::new(0.0, -0.2, 0.0);
    floor.material.base_color = Color::rgb(0.22, 0.24, 0.29);
    floor.physics.body_type = RigidBodyType::Passive;
    floor.physics.shape = ColliderShape::Box;
    scene.objects.push(floor);

    let specs = [
        ("Clay_Ball", -2.2, Color::rgb(0.88, 0.36, 0.32), 0.15),
        ("Rubber_Ball", 0.0, Color::rgb(0.96, 0.78, 0.24), 0.65),
        ("Super_Ball", 2.2, Color::rgb(0.24, 0.82, 0.96), 0.92),
    ];
    let mut last_id = 0;
    for (name, x, col, bounce) in specs {
        let mut s = SceneObject::new(next_obj_id(scene), name, primitives::uv_sphere(0.6, 16, 12));
        s.transform.position = Vec3::new(x, 4.8, 0.0);
        s.material.base_color = col;
        s.material.roughness = 0.28;
        s.smooth_shaded = true;
        s.physics.body_type = RigidBodyType::Active;
        s.physics.shape = ColliderShape::Sphere;
        s.physics.mass = 1.0;
        s.physics.bounciness = bounce;
        last_id = s.id;
        scene.objects.push(s);
    }
    if last_id != 0 {
        scene.select_single(last_id);
    }
    snapshot_initial_poses(scene);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gravity_drop_lands_cleanly_on_floor() {
        let mut scene = Scene::new();
        let mut cube = SceneObject::new(next_obj_id(&mut scene), "DropCube", primitives::cube(1.0));
        cube.transform.position = Vec3::new(0.0, 4.0, 0.0);
        cube.physics.body_type = RigidBodyType::Active;
        cube.physics.bounciness = 0.0;
        scene.objects.push(cube);

        for _ in 0..120 {
            assert!(step_scene_physics(&mut scene, 1.0 / 60.0));
        }
        let y = scene.objects[0].transform.position.y;
        assert!((y - 0.5).abs() < 0.05, "expected cube center resting at y=0.5, got {}", y);
    }

    #[test]
    fn bouncy_sphere_rebounds_and_resets() {
        let mut scene = Scene::new();
        spawn_bounce_demo(&mut scene);
        let start_y = scene.objects[3].transform.position.y;
        let mut hit_bottom = false;
        let mut rebounded = false;
        for _ in 0..90 {
            step_scene_physics(&mut scene, 1.0 / 60.0);
            let y = scene.objects[3].transform.position.y;
            let vy = scene.objects[3].physics.velocity.y;
            if y < 0.9 { hit_bottom = true; }
            if hit_bottom && vy > 2.0 { rebounded = true; break; }
        }
        assert!(hit_bottom && rebounded, "super bouncy ball should rebound upward after floor hit");
        assert!(reset_physics(&mut scene));
        assert!((scene.objects[3].transform.position.y - start_y).abs() < 1e-4);
    }

    #[test]
    fn tower_demo_and_bake_to_keyframes() {
        let mut scene = Scene::new();
        spawn_tower_demo(&mut scene);
        let keys = bake_physics_to_keyframes(&mut scene, 1, 45);
        assert!(keys > 100, "expected baked keyframes across tower & ball, got {}", keys);
        let ball = scene.objects.iter().find(|o| o.name == "Wrecking_Sphere").unwrap();
        assert!(ball.anim_track.keyframes.len() >= 20);
        let first_z = ball.anim_track.keyframes.first().unwrap().position.z;
        let last_z = ball.anim_track.keyframes.last().unwrap().position.z;
        assert!(last_z < first_z - 1.0, "ball should travel toward tower: {} -> {}", first_z, last_z);
    }
}
