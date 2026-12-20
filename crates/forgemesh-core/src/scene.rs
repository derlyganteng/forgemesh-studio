//! Multi-object 3D Scene, Editor Modes, Flat/Smooth Shading, PBR Attributes, and Undo/Redo HistoryStack.

use crate::physics::{PhysicsWorld, RigidBodyProps};
use crate::vfx::VfxSystem;
use crate::anim::{ObjectAnimTrack, TimelineState};
use crate::material::{Material, TextureCanvas, TextureCoordMode, TexturePreviewMode, TextureProjection, TextureSettings};
use crate::math::{Color, Mat4, Vec3};
use crate::mesh::Mesh;
use crate::rig::{AnimationClip, Skeleton};
use crate::voxel::VoxelGrid;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditMode {
    Poly,
    Sculpt,
    Cad,
    Voxel,
    Paint,
    Rig,
    Render,
    Uv,
}

impl EditMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Poly => "Poly",
            Self::Sculpt => "Sculpt",
            Self::Cad => "CAD",
            Self::Voxel => "Voxel",
            Self::Paint => "Paint",
            Self::Rig => "Rig",
            Self::Render => "Render",
            Self::Uv => "UV / Retopo",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Transform {
    pub position: Vec3,
    pub rotation_deg: Vec3,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self { position: Vec3::ZERO, rotation_deg: Vec3::ZERO, scale: Vec3::ONE }
    }
}

impl Transform {
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_trs(self.position, self.rotation_deg, self.scale)
    }
}

#[derive(Debug, Clone)]
pub enum ModifierKind {
    Subsurf(u32),
    Solidify(f32),
    Mirror(u8),
    ArrayLinear(usize, f32),
    ArrayRadial(usize, f32),
    Bevel(f32),
    Twist(f32),
    Taper(f32),
    Bend(f32),
}

impl ModifierKind {
    pub fn label(&self) -> String {
        match self {
            Self::Subsurf(l) => format!("Subsurf L{}", l),
            Self::Solidify(t) => format!("Solidify {:.2}", t),
            Self::Mirror(ax) => format!("Mirror {}", match ax { 0 => "X", 1 => "Y", _ => "Z" }),
            Self::ArrayLinear(n, _) => format!("Array {}x", n),
            Self::ArrayRadial(n, r) => format!("Radial {}x r{:.2}", n, r),
            Self::Bevel(w) => format!("Bevel {:.2}", w),
            Self::Twist(a) => format!("Twist {:.0}deg", a),
            Self::Taper(f) => format!("Taper {:.2}", f),
            Self::Bend(a) => format!("Bend {:.0}deg", a),
        }
    }

    pub fn apply(&self, mesh: &Mesh) -> Mesh {
        match *self {
            Self::Subsurf(lvl) => crate::poly_ops::subdivide_catmull_clark(mesh, lvl as usize),
            Self::Solidify(thick) => crate::poly_ops::solidify(mesh, thick),
            Self::Mirror(ax) => {
                let axis = match ax {
                    0 => crate::poly_ops::Axis::X,
                    1 => crate::poly_ops::Axis::Y,
                    _ => crate::poly_ops::Axis::Z,
                };
                crate::poly_ops::mirror_merge(mesh, axis)
            }
            Self::ArrayLinear(count, step) => {
                let mut out = mesh.clone();
                for i in 1..count.max(1) {
                    let mut c = mesh.clone();
                    for v in &mut c.vertices { v.x += step * (i as f32); }
                    out = crate::poly_ops::merge(&out, &c);
                }
                out
            }
            Self::ArrayRadial(count, radius) => {
                let n = count.max(1);
                let mut acc = Mesh::empty();
                for i in 0..n {
                    let deg = 360.0 * (i as f32) / (n as f32);
                    let mut copy = mesh.clone();
                    if radius.abs() > 1e-5 {
                        crate::poly_ops::translate(&mut copy, Vec3::new(radius, 0.0, 0.0));
                    }
                    crate::poly_ops::rotate_euler_deg(&mut copy, Vec3::new(0.0, deg, 0.0));
                    acc = crate::poly_ops::merge(&acc, &copy);
                }
                acc
            }
            Self::Bevel(w) => {
                let mut m = mesh.clone();
                let all: Vec<usize> = (0..m.faces.len()).collect();
                crate::poly_ops::bevel_faces(&mut m, &all, w);
                m
            }
            Self::Twist(angle_deg) => {
                let mut m = mesh.clone();
                crate::poly_ops::deform_twist(&mut m, angle_deg);
                m
            }
            Self::Taper(factor) => {
                let mut m = mesh.clone();
                crate::poly_ops::deform_taper(&mut m, factor);
                m
            }
            Self::Bend(angle_deg) => {
                let mut m = mesh.clone();
                crate::poly_ops::deform_bend(&mut m, angle_deg);
                m
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModifierEntry {
    pub kind: ModifierKind,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct ShapeKey {
    pub name: String,
    pub deltas: Vec<Vec3>,
    pub weight: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    Mesh,
    Camera,
    Light(LightKind),
    Group,
}

impl ObjectKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mesh => "mesh",
            Self::Camera => "camera",
            Self::Group => "group",
            Self::Light(LightKind::Sun) => "light_sun",
            Self::Light(LightKind::Point) => "light_point",
            Self::Light(LightKind::Spot) => "light_spot",
            Self::Light(LightKind::Area) => "light_area",
        }
    }
}

/// Computes XYZ Euler degrees (matching Mat4::from_euler_deg = Rz * Ry * Rx)
/// so an object's local -Z forward axis aims from `eye` toward `target`.
pub fn look_at_euler_deg(eye: Vec3, target: Vec3) -> Vec3 {
    let d = (target - eye).normalize();
    let pitch_deg = d.y.clamp(-0.9999, 0.9999).asin().to_degrees();
    let yaw_deg = (-d.x).atan2(-d.z).to_degrees();
    Vec3::new(pitch_deg, yaw_deg, 0.0)
}

#[derive(Debug, Clone)]
pub struct SceneObject {
    pub id: u64,
    pub name: String,
    pub kind: ObjectKind,
    pub mesh: Mesh,
    pub transform: Transform,
    pub material: Material,
    pub texture: TextureCanvas,
    pub skeleton: Skeleton,
    pub clip: Option<AnimationClip>,
    pub anim_track: ObjectAnimTrack,
    pub modifiers: Vec<ModifierEntry>,
    pub shape_keys: Vec<ShapeKey>,
    pub visible: bool,
    pub smooth_shaded: bool,
    pub parent_id: Option<u64>,
    pub camera_fov_deg: f32,
    pub light_intensity: f32,
    pub has_custom_texture: bool,
    pub tex_settings: TextureSettings,
    pub physics: RigidBodyProps,
}

impl SceneObject {
    pub fn new(id: u64, name: impl Into<String>, mesh: Mesh) -> Self {
        let mut obj = Self {
            id,
            name: name.into(),
            kind: ObjectKind::Mesh,
            mesh,
            transform: Transform::default(),
            material: Material::default(),
            texture: TextureCanvas::new(64, 64, Color::WHITE),
            skeleton: Skeleton::new(),
            clip: None,
            anim_track: ObjectAnimTrack::default(),
            modifiers: Vec::new(),
            shape_keys: Vec::new(),
            visible: true,
            smooth_shaded: false, // Blender Default Cube starts Crisp Flat-Shaded!
            parent_id: None,
            camera_fov_deg: 45.0,
            light_intensity: 2.5,
            has_custom_texture: false,
            tex_settings: TextureSettings::default(),
            physics: RigidBodyProps::default(),
        };
        obj.mesh.ensure_attributes();
        obj
    }

    pub fn new_camera(id: u64, name: impl Into<String>, fov_deg: f32) -> Self {
        let mut obj = Self::new(id, name, Mesh::empty());
        obj.kind = ObjectKind::Camera;
        obj.camera_fov_deg = fov_deg.clamp(15.0, 120.0);
        obj.material.base_color = Color::rgb(0.95, 0.82, 0.32);
        obj
    }

    pub fn new_light(id: u64, name: impl Into<String>, kind: LightKind, color: Color, intensity: f32) -> Self {
        let mut obj = Self::new(id, name, Mesh::empty());
        obj.kind = ObjectKind::Light(kind);
        obj.material.base_color = color;
        obj.light_intensity = intensity.clamp(0.0, 20.0);
        obj
    }

    pub fn new_group(id: u64, name: impl Into<String>) -> Self {
        let mut obj = Self::new(id, name, Mesh::empty());
        obj.kind = ObjectKind::Group;
        obj
    }

    pub fn is_renderable_mesh(&self) -> bool {
        self.kind == ObjectKind::Mesh && !self.mesh.vertices.is_empty()
    }

    /// Blender-order non-destructive evaluation: Base Mesh -> Shape Keys -> Modifier Stack.
    pub fn evaluated_mesh(&self) -> Mesh {
        let mut m = self.mesh.clone();
        // 1. Apply active Shape Keys (morph targets)
        for sk in &self.shape_keys {
            if sk.weight.abs() > 1e-4 {
                let n = m.vertices.len().min(sk.deltas.len());
                for i in 0..n {
                    m.vertices[i] += sk.deltas[i] * sk.weight;
                }
            }
        }
        // 2. Evaluate enabled non-destructive Modifiers in stack order
        for entry in &self.modifiers {
            if entry.enabled {
                m = entry.kind.apply(&m);
            }
        }
        m.ensure_attributes();
        m
    }

    pub fn world_mesh_with_matrix(&self, anim_time_sec: Option<f32>, world_mat: Mat4) -> Mesh {
        let eval = self.evaluated_mesh();
        let posed = if let (Some(t), Some(clip)) = (anim_time_sec, &self.clip) {
            if !self.skeleton.bones.is_empty() && eval.vertices.len() == self.mesh.vertices.len() {
                let rots = clip.sample(t, self.skeleton.bones.len());
                self.skeleton.deform_mesh(&eval, Some(&rots))
            } else {
                eval
            }
        } else if !self.skeleton.bones.is_empty() && self.skeleton.has_active_pose() && eval.vertices.len() == self.mesh.vertices.len() {
            self.skeleton.deform_mesh(&eval, None)
        } else {
            eval
        };
        posed.transformed(world_mat)
    }

    pub fn world_mesh(&self, anim_time_sec: Option<f32>) -> Mesh {
        self.world_mesh_with_matrix(anim_time_sec, self.transform.matrix())
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    Sun = 1,
    Point = 2,
    Spot = 3,
    Area = 4,
}

impl LightKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sun => "Sun",
            Self::Point => "Point",
            Self::Spot => "Spot",
            Self::Area => "Area",
        }
    }
    pub fn as_f32(self) -> f32 {
        (self as u32) as f32
    }
}

#[derive(Debug, Clone)]
pub struct SceneLight {
    pub id: u64,
    pub name: String,
    pub kind: LightKind,
    pub position: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct SceneLighting {
    pub env_preset: u32,       // 0=Studio, 1=Sunset, 2=Night, 3=Clay
    pub exposure: f32,         // 0.3 .. 2.5
    pub ibl_strength: f32,     // 0.0 .. 2.0
    pub ao_strength: f32,      // 0.0 .. 1.5
    pub sun_azimuth_deg: f32,  // rotates directional key light
    pub lights: Vec<SceneLight>,
    pub next_light_id: u64,
}

impl Default for SceneLighting {
    fn default() -> Self {
        Self {
            env_preset: 0,
            exposure: 1.05,
            ibl_strength: 0.72,
            ao_strength: 0.65,
            sun_azimuth_deg: 35.0,
            lights: vec![
                SceneLight {
                    id: 1,
                    name: "Key Sun".into(),
                    kind: LightKind::Sun,
                    position: Vec3::new(3.2, 4.6, 3.0),
                    color: [1.0, 0.96, 0.91],
                    intensity: 2.85,
                    enabled: true,
                },
                SceneLight {
                    id: 2,
                    name: "Fill Point".into(),
                    kind: LightKind::Point,
                    position: Vec3::new(-4.2, 2.4, -2.5),
                    color: [0.76, 0.86, 1.0],
                    intensity: 1.35,
                    enabled: true,
                },
                SceneLight {
                    id: 3,
                    name: "Rim Spot".into(),
                    kind: LightKind::Spot,
                    position: Vec3::new(-1.2, 3.2, -4.5),
                    color: [0.88, 0.94, 1.0],
                    intensity: 1.45,
                    enabled: true,
                },
            ],
            next_light_id: 4,
        }
    }
}

impl SceneLighting {
    pub fn env_name(&self) -> &'static str {
        match self.env_preset {
            1 => "Sunset",
            2 => "Night",
            3 => "Clay",
            _ => "Studio",
        }
    }

    pub fn add_light(&mut self, kind: LightKind) -> &SceneLight {
        let id = self.next_light_id;
        self.next_light_id += 1;
        let idx = self.lights.len();
        let (pos, col, inten) = match kind {
            LightKind::Sun => (Vec3::new(3.0, 5.0, 2.5), [1.0, 0.96, 0.90], 2.6),
            LightKind::Point => (Vec3::new(2.2 - (idx as f32) * 1.1, 2.4, 2.2), [1.0, 0.88, 0.74], 2.2),
            LightKind::Spot => (Vec3::new(-2.4, 3.8, 2.4), [0.85, 0.93, 1.0], 2.4),
            LightKind::Area => (Vec3::new(0.0, 4.2, 1.8), [0.96, 0.98, 1.0], 2.0),
        };
        let name = format!("{} {}", kind.as_str(), id);
        if self.lights.len() >= 4 {
            self.lights.remove(0);
        }
        self.lights.push(SceneLight {
            id, name, kind, position: pos, color: col, intensity: inten, enabled: true,
        });
        self.lights.last().unwrap()
    }
}

#[derive(Debug, Clone)]
pub struct RenderSettings {
    pub res_preset: u32, // 0=HD 1280x720, 1=FHD 1920x1080, 2=Square 1024x1024
    pub transparent_bg: bool,
    pub clay_pass: bool,
    pub wireframe_pass: bool,
    pub show_grid: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            res_preset: 0,
            transparent_bg: false,
            clay_pass: false,
            wireframe_pass: false,
            show_grid: true,
        }
    }
}

impl RenderSettings {
    pub fn dimensions(&self) -> (usize, usize) {
        match self.res_preset {
            1 => (1920, 1080),
            2 => (1024, 1024),
            _ => (1280, 720),
        }
    }
    pub fn res_label(&self) -> &'static str {
        match self.res_preset {
            1 => "1080p",
            2 => "1024²",
            _ => "720p",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub label: String,
    pub objects: Vec<SceneObject>,
    pub selected_id: Option<u64>,
    pub selected_ids: HashSet<u64>,
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub objects: Vec<SceneObject>,
    pub selected_id: Option<u64>,
    pub selected_ids: HashSet<u64>,
    pub active_camera_id: Option<u64>,
    pub mode: EditMode,
    pub voxel_grid: VoxelGrid,
    pub next_id: u64,
    pub timeline: TimelineState,
    pub lighting: SceneLighting,
    pub render_settings: RenderSettings,
    pub physics: PhysicsWorld,
    pub vfx: VfxSystem,
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
}

impl Default for Scene {
    fn default() -> Self { Self::new() }
}

impl Scene {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            selected_id: None,
            selected_ids: HashSet::new(),
            active_camera_id: None,
            mode: EditMode::Poly,
            voxel_grid: VoxelGrid::new(0.4),
            next_id: 1,
            timeline: TimelineState::default(),
            lighting: SceneLighting::default(),
            render_settings: RenderSettings::default(),
            physics: PhysicsWorld::default(),
            vfx: VfxSystem::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn push_undo(&mut self, label: impl Into<String>) {
        self.undo_stack.push(HistoryEntry {
            label: label.into(),
            objects: self.objects.clone(),
            selected_id: self.selected_id,
            selected_ids: self.selected_ids.clone(),
        });
        if self.undo_stack.len() > 64 { self.undo_stack.remove(0); }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> Option<String> {
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(HistoryEntry {
            label: prev.label.clone(),
            objects: self.objects.clone(),
            selected_id: self.selected_id,
            selected_ids: self.selected_ids.clone(),
        });
        self.objects = prev.objects;
        self.selected_id = prev.selected_id;
        self.selected_ids = prev.selected_ids;
        Some(prev.label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(HistoryEntry {
            label: next.label.clone(),
            objects: self.objects.clone(),
            selected_id: self.selected_id,
            selected_ids: self.selected_ids.clone(),
        });
        self.objects = next.objects;
        self.selected_id = next.selected_id;
        self.selected_ids = next.selected_ids;
        Some(next.label)
    }

    pub fn is_selected(&self, id: u64) -> bool {
        self.selected_id == Some(id) || self.selected_ids.contains(&id)
    }

    pub fn select_single(&mut self, id: u64) {
        self.selected_ids.clear();
        self.selected_ids.insert(id);
        self.selected_id = Some(id);
    }

    pub fn toggle_select(&mut self, id: u64) -> bool {
        if self.selected_ids.contains(&id) {
            self.selected_ids.remove(&id);
            if self.selected_id == Some(id) {
                self.selected_id = self.selected_ids.iter().copied().next();
            }
            false
        } else {
            self.selected_ids.insert(id);
            self.selected_id = Some(id);
            true
        }
    }

    pub fn select_all_objects(&mut self) {
        self.selected_ids.clear();
        for o in &self.objects {
            self.selected_ids.insert(o.id);
        }
        if self.selected_id.is_none() {
            self.selected_id = self.objects.last().map(|o| o.id);
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected_ids.clear();
        self.selected_id = None;
    }

    pub fn all_selected_ids(&self) -> Vec<u64> {
        let mut out: Vec<u64> = self.objects.iter()
            .filter(|o| self.is_selected(o.id))
            .map(|o| o.id)
            .collect();
        if out.is_empty() {
            if let Some(id) = self.selected_id { out.push(id); }
        }
        out
    }

    pub fn add_object(&mut self, name: impl Into<String>, mesh: Mesh) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let base_name = name.into();
        let unique_name = if self.objects.iter().any(|o| o.name == base_name) {
            let mut idx = 2usize;
            loop {
                let cand = format!("{}.{:03}", base_name, idx);
                if !self.objects.iter().any(|o| o.name == cand) {
                    break cand;
                }
                idx += 1;
            }
        } else {
            base_name
        };
        self.objects.push(SceneObject::new(id, unique_name, mesh));
        self.select_single(id);
        id
    }

    fn unique_name(&self, base_name: String) -> String {
        if self.objects.iter().any(|o| o.name == base_name) {
            let mut idx = 2usize;
            loop {
                let cand = format!("{}.{:03}", base_name, idx);
                if !self.objects.iter().any(|o| o.name == cand) {
                    return cand;
                }
                idx += 1;
            }
        } else {
            base_name
        }
    }

    pub fn add_camera(&mut self, name: impl Into<String>, position: Vec3, target: Option<Vec3>, fov_deg: f32) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let uname = self.unique_name(name.into());
        let mut obj = SceneObject::new_camera(id, uname, fov_deg);
        obj.transform.position = position;
        if let Some(t) = target {
            obj.transform.rotation_deg = look_at_euler_deg(position, t);
        }
        self.objects.push(obj);
        self.active_camera_id = Some(id);
        self.select_single(id);
        id
    }

    pub fn add_light_object(
        &mut self,
        name: impl Into<String>,
        kind: LightKind,
        position: Vec3,
        color: Color,
        intensity: f32,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let uname = self.unique_name(name.into());
        let mut obj = SceneObject::new_light(id, uname, kind, color, intensity);
        obj.transform.position = position;
        if matches!(kind, LightKind::Sun | LightKind::Spot) {
            obj.transform.rotation_deg = look_at_euler_deg(position, Vec3::ZERO);
        }
        self.objects.push(obj);
        self.select_single(id);
        self.sync_lights_from_objects();
        id
    }

    pub fn set_active_camera(&mut self, id: u64) -> Result<(), String> {
        if let Some(obj) = self.objects.iter().find(|o| o.id == id) {
            if obj.kind == ObjectKind::Camera {
                self.active_camera_id = Some(id);
                return Ok(());
            }
            return Err(format!("Object '{}' is not a Camera", obj.name));
        }
        Err(format!("Camera object {} not found", id))
    }

    pub fn active_camera_object(&self) -> Option<&SceneObject> {
        if let Some(cid) = self.active_camera_id {
            if let Some(obj) = self.objects.iter().find(|o| o.id == cid && o.kind == ObjectKind::Camera) {
                return Some(obj);
            }
        }
        self.objects.iter().find(|o| o.kind == ObjectKind::Camera)
    }

    /// Computes `(view_proj, eye, forward, up, fov_deg)` from the active Camera object's world matrix.
    pub fn active_camera_view_proj(&self, aspect: f32) -> Option<(Mat4, Vec3, Vec3, Vec3, f32)> {
        let cam = self.active_camera_object()?;
        let m = self.world_matrix_of(cam.id);
        let eye = m.transform_point(Vec3::ZERO);
        let fwd = (m.transform_point(Vec3::new(0.0, 0.0, -1.0)) - eye).normalize();
        let mut up = (m.transform_point(Vec3::Y) - eye).normalize();
        if fwd.cross(up).length_sq() < 1e-6 {
            up = Vec3::Y;
        }
        let fov = cam.camera_fov_deg.clamp(15.0, 120.0);
        let view = Mat4::look_at(eye, eye + fwd, up);
        let proj = Mat4::perspective(fov.to_radians(), aspect.max(0.1), 0.05, 250.0);
        Some((proj.mul_mat4(view), eye, fwd, up, fov))
    }

    /// Syncs world positions, colors, intensities, and visibility of `ObjectKind::Light` scene objects
    /// into `self.lighting.lights` (up to 4 GPU lights).
    pub fn sync_lights_from_objects(&mut self) {
        let mut synced: Vec<SceneLight> = Vec::new();
        for obj in &self.objects {
            if let ObjectKind::Light(kind) = obj.kind {
                let world_pos = self.world_matrix_of(obj.id).transform_point(Vec3::ZERO);
                let c = obj.material.base_color;
                synced.push(SceneLight {
                    id: obj.id,
                    name: obj.name.clone(),
                    kind,
                    position: world_pos,
                    color: [c.r, c.g, c.b],
                    intensity: obj.light_intensity,
                    enabled: self.is_effectively_visible(obj.id),
                });
                if synced.len() >= 4 {
                    break;
                }
            }
        }
        if !synced.is_empty() {
            self.lighting.lights = synced;
        }
    }

    pub fn selected(&self) -> Option<&SceneObject> {
        let id = self.selected_id?;
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn selected_mut(&mut self) -> Option<&mut SceneObject> {
        let id = self.selected_id?;
        self.objects.iter_mut().find(|o| o.id == id)
    }

    /// Computes accumulated world transform matrix by walking parent_id chain (cycle-safe).
    pub fn world_matrix_of(&self, id: u64) -> Mat4 {
        let mut chain: Vec<Mat4> = Vec::with_capacity(8);
        let mut cur = Some(id);
        let mut steps = 0usize;
        while let Some(cid) = cur {
            if steps >= 32 {
                break;
            }
            steps += 1;
            if let Some(obj) = self.objects.iter().find(|o| o.id == cid) {
                chain.push(obj.transform.matrix());
                cur = obj.parent_id;
            } else {
                break;
            }
        }
        let mut acc = Mat4::IDENTITY;
        for m in chain.into_iter().rev() {
            acc = acc.mul_mat4(m);
        }
        acc
    }

    /// Evaluates an object's mesh in full scene world space (including parent hierarchy).
    pub fn object_world_mesh(&self, obj: &SceneObject, anim_time_sec: Option<f32>) -> Mesh {
        obj.world_mesh_with_matrix(anim_time_sec, self.world_matrix_of(obj.id))
    }

    /// Returns true only if this object and every ancestor in its parent chain are visible.
    pub fn is_effectively_visible(&self, id: u64) -> bool {
        let mut cur = Some(id);
        let mut steps = 0usize;
        while let Some(cid) = cur {
            if steps > 32 { break; }
            steps += 1;
            if let Some(o) = self.objects.iter().find(|o| o.id == cid) {
                if !o.visible { return false; }
                cur = o.parent_id;
            } else {
                break;
            }
        }
        true
    }

    /// Creates an empty Group (folder/transform container) node and selects it.
    pub fn add_group(&mut self, name: impl Into<String>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let obj = SceneObject::new_group(id, name);
        self.objects.push(obj);
        self.selected_id = Some(id);
        self.selected_ids.clear();
        self.selected_ids.insert(id);
        id
    }

    /// Groups all currently selected objects into a new Group node positioned at their centroid.
    /// Preserves world positions of direct children. If nothing is selected, creates an empty Group.
    pub fn group_selected(&mut self, name: impl Into<String>) -> u64 {
        let sel = self.all_selected_ids();
        if sel.is_empty() {
            return self.add_group(name);
        }
        let sel_set: std::collections::HashSet<u64> = sel.iter().copied().collect();
        let mut top_ids: Vec<u64> = Vec::new();
        for &id in &sel {
            let mut has_sel_ancestor = false;
            let mut cur = self.objects.iter().find(|o| o.id == id).and_then(|o| o.parent_id);
            let mut steps = 0usize;
            while let Some(pid) = cur {
                if steps > 32 { break; }
                steps += 1;
                if sel_set.contains(&pid) {
                    has_sel_ancestor = true;
                    break;
                }
                cur = self.objects.iter().find(|o| o.id == pid).and_then(|o| o.parent_id);
            }
            if !has_sel_ancestor {
                top_ids.push(id);
            }
        }
        if top_ids.is_empty() {
            return self.add_group(name);
        }

        let first_parent = self.objects.iter().find(|o| o.id == top_ids[0]).and_then(|o| o.parent_id);
        let common_parent = if top_ids.iter().all(|&id| {
            self.objects.iter().find(|o| o.id == id).and_then(|o| o.parent_id) == first_parent
        }) {
            first_parent
        } else {
            None
        };

        let mut centroid = Vec3::ZERO;
        let mut cnt = 0.0f32;
        for &id in &top_ids {
            if let Some(o) = self.objects.iter().find(|o| o.id == id) {
                centroid += o.transform.position;
                cnt += 1.0;
            }
        }
        if cnt > 0.0 {
            centroid = centroid * (1.0 / cnt);
        }

        let gid = self.next_id;
        self.next_id += 1;
        let mut grp = SceneObject::new_group(gid, name);
        grp.parent_id = common_parent;
        grp.transform.position = centroid;
        self.objects.push(grp);

        for &cid in &top_ids {
            if let Some(o) = self.objects.iter_mut().find(|o| o.id == cid) {
                o.parent_id = Some(gid);
                o.transform.position -= centroid;
            }
        }
        self.selected_id = Some(gid);
        self.selected_ids.clear();
        self.selected_ids.insert(gid);
        gid
    }

    /// Ungroups a Group node (re-parenting its direct children to its parent and deleting the Group),
    /// or if called on a non-group parent, unparents its direct children without deleting the mesh.
    pub fn ungroup(&mut self, group_id: u64) -> Result<usize, String> {
        let (g_parent, g_pos, g_kind) = match self.objects.iter().find(|o| o.id == group_id) {
            Some(o) => (o.parent_id, o.transform.position, o.kind),
            None => return Err(format!("Object {} not found", group_id)),
        };
        let child_ids: Vec<u64> = self.objects.iter()
            .filter(|o| o.parent_id == Some(group_id))
            .map(|o| o.id)
            .collect();
        for &cid in &child_ids {
            if let Some(c) = self.objects.iter_mut().find(|o| o.id == cid) {
                c.parent_id = g_parent;
                c.transform.position += g_pos;
            }
        }
        for em in &mut self.vfx.emitters {
            if em.parent_id == Some(group_id) {
                em.parent_id = g_parent;
            }
        }
        if g_kind == ObjectKind::Group {
            self.objects.retain(|o| o.id != group_id);
            self.selected_ids.remove(&group_id);
            if self.selected_id == Some(group_id) {
                self.selected_id = child_ids.first().copied().or(g_parent);
                self.selected_ids.clear();
                if let Some(sid) = self.selected_id {
                    self.selected_ids.insert(sid);
                }
            }
        }
        Ok(child_ids.len())
    }

    /// Sets or clears an object's parent with cycle detection.
    pub fn set_parent(&mut self, child_id: u64, parent_id: Option<u64>) -> Result<(), String> {
        if !self.objects.iter().any(|o| o.id == child_id) {
            return Err(format!("Object {} not found", child_id));
        }
        if let Some(pid) = parent_id {
            if pid == child_id {
                return Err("Cannot parent an object to itself".to_string());
            }
            if !self.objects.iter().any(|o| o.id == pid) {
                return Err(format!("Parent object {} not found", pid));
            }
            let mut cur = Some(pid);
            let mut steps = 0usize;
            while let Some(cid) = cur {
                if cid == child_id {
                    return Err("Cycle detected in parent-child hierarchy".to_string());
                }
                if steps >= 64 {
                    break;
                }
                steps += 1;
                cur = self.objects.iter().find(|o| o.id == cid).and_then(|o| o.parent_id);
            }
        }
        if let Some(obj) = self.objects.iter_mut().find(|o| o.id == child_id) {
            obj.parent_id = parent_id;
        }
        Ok(())
    }

    pub fn children_of(&self, parent_id: u64) -> Vec<u64> {
        self.objects
            .iter()
            .filter(|o| o.parent_id == Some(parent_id))
            .map(|o| o.id)
            .collect()
    }

    /// Computes exact world-space AABB (min, max) for a single object.
    pub fn object_world_bounds(&self, obj: &SceneObject, anim_time_sec: Option<f32>) -> Option<(Vec3, Vec3)> {
        let wm = self.object_world_mesh(obj, anim_time_sec);
        if wm.vertices.is_empty() {
            return None;
        }
        let mut mn = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut mx = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for &v in &wm.vertices {
            mn = Vec3::new(mn.x.min(v.x), mn.y.min(v.y), mn.z.min(v.z));
            mx = Vec3::new(mx.x.max(v.x), mx.y.max(v.y), mx.z.max(v.z));
        }
        Some((mn, mx))
    }

    /// Computes exact world-space AABB (min, max) across all visible objects in the scene.
    pub fn scene_world_bounds(&self, anim_time_sec: Option<f32>) -> Option<(Vec3, Vec3)> {
        let mut mn = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut mx = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        let mut any = false;
        for obj in &self.objects {
            if !obj.visible || !obj.is_renderable_mesh() {
                continue;
            }
            if let Some((omn, omx)) = self.object_world_bounds(obj, anim_time_sec) {
                mn = Vec3::new(mn.x.min(omn.x), mn.y.min(omn.y), mn.z.min(omn.z));
                mx = Vec3::new(mx.x.max(omx.x), mx.y.max(omx.y), mx.z.max(omx.z));
                any = true;
            }
        }
        if any { Some((mn, mx)) } else { None }
    }

    pub fn evaluate_frame(&mut self, frame: f32) {
        self.timeline.current_frame = frame;
        for obj in &mut self.objects {
            if let Some(tr) = obj.anim_track.sample(frame) {
                obj.transform = tr;
            }
        }
        self.sync_lights_from_objects();
    }

    pub fn total_triangles(&self) -> usize {
        self.objects.iter().filter(|o| o.visible && o.is_renderable_mesh()).map(|o| o.mesh.triangulate().len()).sum()
    }

    /// Exports interleaved GPU buffer `(pos.xyz, norm.xyz, color.rgb)` for compatibility.
    pub fn build_gl_vertex_buffer(&self, anim_time_sec: Option<f32>) -> Vec<f32> {
        let mut out = Vec::new();
        for obj in &self.objects {
            if !self.is_effectively_visible(obj.id) || !obj.is_renderable_mesh() { continue; }
            let wm = self.object_world_mesh(obj, anim_time_sec);
            let smooth_normals = if obj.smooth_shaded { Some(wm.compute_vertex_normals()) } else { None };
            let tris = wm.triangulate();
            let base = obj.material.base_color;
            for [a, b, c] in tris {
                let pa = wm.vertices[a];
                let pb = wm.vertices[b];
                let pc = wm.vertices[c];
                let flat_n = (pb - pa).cross(pc - pa).normalize();
                for (idx, p) in [(a, pa), (b, pb), (c, pc)] {
                    let n = match &smooth_normals {
                        Some(sn) => sn[idx],
                        None => flat_n,
                    };
                    let vc = wm.colors.get(idx).copied().unwrap_or(Color::WHITE);
                    out.extend_from_slice(&[
                        p.x, p.y, p.z,
                        n.x, n.y, n.z,
                        (base.r * vc.r).clamp(0.0, 1.0),
                        (base.g * vc.g).clamp(0.0, 1.0),
                        (base.b * vc.b).clamp(0.0, 1.0),
                    ]);
                }
            }
        }
        out
    }

    /// Exports interleaved PBR GPU buffer (12 floats per vertex):
    /// `pos.xyz (3), norm.xyz (3), color.rgb (3), metallic (1), roughness (1), highlight_flag (1)`
    /// `highlight_flag`: 0.0 = normal, 1.0 = selected object rim, 2.0 = selected face in Edit Mode.
    pub fn build_gl_pbr_vertex_buffer(
        &self,
        anim_time_sec: Option<f32>,
        edit_mode_active: bool,
        selected_faces: &HashSet<usize>,
        uv_checker: bool,
    ) -> Vec<f32> {
        let mut out = Vec::new();
        for obj in &self.objects {
            if !self.is_effectively_visible(obj.id) || !obj.is_renderable_mesh() { continue; }
            let wm = self.object_world_mesh(obj, anim_time_sec);
            let smooth_normals = if obj.smooth_shaded { Some(wm.compute_vertex_normals()) } else { None };
            let base = obj.material.base_color;
            let met = obj.material.metallic.clamp(0.0, 1.0);
            let rough = obj.material.roughness.clamp(0.05, 1.0);
            let is_sel_obj = self.selected_id == Some(obj.id);

            for (fi, face) in wm.faces.iter().enumerate() {
                if face.len() < 3 { continue; }
                let hflag = if is_sel_obj && edit_mode_active && selected_faces.contains(&fi) {
                    2.0f32
                } else if is_sel_obj && !edit_mode_active {
                    1.0f32
                } else {
                    0.0f32
                };
                for k in 1..(face.len() - 1) {
                    let a = face[0];
                    let b = face[k];
                    let c = face[k + 1];
                    let pa = wm.vertices[a];
                    let pb = wm.vertices[b];
                    let pc = wm.vertices[c];
                    let flat_n = (pb - pa).cross(pc - pa).normalize();
                    for (idx, p) in [(a, pa), (b, pb), (c, pc)] {
                        let n = match &smooth_normals {
                            Some(sn) => sn[idx],
                            None => flat_n,
                        };
                        let vc = wm.colors.get(idx).copied().unwrap_or(Color::WHITE);
                        let (mut cr, mut cg, mut cb) = (
                            (base.r * vc.r).clamp(0.0, 1.0),
                            (base.g * vc.g).clamp(0.0, 1.0),
                            (base.b * vc.b).clamp(0.0, 1.0),
                        );
                        let mut v_met = met;
                        let mut v_rough = rough;
                        if uv_checker {
                            let uv = wm.uvs.get(idx).copied().unwrap_or(crate::math::Vec2::ZERO);
                            let cu = (uv.x * 8.0).floor() as i32;
                            let cv = (uv.y * 8.0).floor() as i32;
                            if ((cu + cv) & 1) == 0 {
                                cr = 0.90; cg = 0.92; cb = 0.96;
                            } else {
                                cr = 0.20; cg = 0.48; cb = 0.88;
                            }
                        } else if obj.material.shader != crate::material::ProceduralShader::Solid {
                            let uv = wm.uvs.get(idx).copied().unwrap_or(crate::math::Vec2::ZERO);
                            let (scol, sr, sm) = obj.material.shader.sample(
                                p, uv, obj.material.shader_scale,
                                Color::rgb(cr, cg, cb), v_rough, v_met,
                            );
                            cr = scol.r; cg = scol.g; cb = scol.b;
                            v_rough = sr; v_met = sm;
                        }
                        if obj.material.emissive.r > 0.01 || obj.material.emissive.g > 0.01 || obj.material.emissive.b > 0.01 {
                            cr = (cr + obj.material.emissive.r * 0.85).clamp(0.0, 1.0);
                            cg = (cg + obj.material.emissive.g * 0.85).clamp(0.0, 1.0);
                            cb = (cb + obj.material.emissive.b * 0.85).clamp(0.0, 1.0);
                        }
                        out.extend_from_slice(&[
                            p.x, p.y, p.z,
                            n.x, n.y, n.z,
                            cr, cg, cb,
                            v_met,
                            v_rough,
                            hflag,
                        ]);
                    }
                }
            }
        }
        out
    }

    /// Exports 14-float interleaved PBR GPU buffer (`pos(3), norm(3), color(3), metallic(1), roughness(1), highlight(1), uv(2)`)
    /// plus a tightly-packed RGBA8 GPU texture atlas for all objects with `has_custom_texture == true`.
    /// Vertices without a custom texture emit `uv = (-1.0, -1.0)` so the WGSL shader skips texture sampling.
    pub fn build_gl_pbr_vertex_buffer_with_atlas(
        &self,
        anim_time_sec: Option<f32>,
        edit_mode_active: bool,
        selected_faces: &HashSet<usize>,
        uv_checker: bool,
    ) -> (Vec<f32>, Vec<u8>, u32, u32) {
        let (out, atlas, w, h, _) = self.build_gl_pbr_vertex_buffer_with_atlas_and_vfx(
            anim_time_sec, edit_mode_active, selected_faces, uv_checker,
        );
        (out, atlas, w, h)
    }

    pub fn build_gl_pbr_vertex_buffer_with_atlas_and_vfx(
        &self,
        anim_time_sec: Option<f32>,
        edit_mode_active: bool,
        selected_faces: &HashSet<usize>,
        uv_checker: bool,
    ) -> (Vec<f32>, Vec<u8>, u32, u32, std::collections::HashMap<u64, (f32, f32, f32, f32)>) {
        let mut tex_obj_ids: Vec<u64> = Vec::new();
        for obj in &self.objects {
            if self.is_effectively_visible(obj.id) && obj.is_renderable_mesh() && obj.has_custom_texture {
                if tex_obj_ids.len() < 12 {
                    tex_obj_ids.push(obj.id);
                }
            }
        }
        let mut vfx_tex_ids: Vec<u64> = Vec::new();
        for em in &self.vfx.emitters {
            if em.enabled && em.custom_texture.is_some() {
                if tex_obj_ids.len() + vfx_tex_ids.len() < 16 {
                    vfx_tex_ids.push(em.id);
                }
            }
        }
        let total_slots = tex_obj_ids.len() + vfx_tex_ids.len();
        let (grid, tile_px): (usize, usize) = if total_slots == 0 {
            (1, 1)
        } else if total_slots == 1 {
            (1, 256)
        } else if total_slots <= 4 {
            (2, 256)
        } else {
            (4, 256)
        };
        let atlas_w = grid * tile_px;
        let atlas_h = grid * tile_px;
        let mut atlas = vec![255u8; atlas_w * atlas_h * 4];
        if !tex_obj_ids.is_empty() {
            for (slot, &oid) in tex_obj_ids.iter().enumerate() {
                if let Some(obj) = self.objects.iter().find(|o| o.id == oid) {
                    let tx = (slot % grid) * tile_px;
                    let ty = (slot / grid) * tile_px;
                    let ts = &obj.tex_settings;
                    for py in 0..tile_px {
                        let v = (py as f32 + 0.5) / (tile_px as f32);
                        for px in 0..tile_px {
                            let u = (px as f32 + 0.5) / (tile_px as f32);
                            let mut c = obj.texture.sample_with_settings(crate::math::Vec2::new(u, v), ts);
                            if ts.uv_overlay {
                                let step = (tile_px / 8).max(4);
                                if px % step == 0 || py % step == 0 {
                                    c = c.lerp(Color::rgb(0.20, 0.95, 1.0), 0.72);
                                }
                            }
                            let idx = ((ty + py) * atlas_w + (tx + px)) * 4;
                            atlas[idx] = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
                            atlas[idx + 1] = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
                            atlas[idx + 2] = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
                            atlas[idx + 3] = 255;
                        }
                    }
                }
            }
        }
        let mut vfx_tex_rects = std::collections::HashMap::new();
        if !vfx_tex_ids.is_empty() {
            let base_slot = tex_obj_ids.len();
            let inv_grid = 1.0 / (grid as f32);
            for (vi, &eid) in vfx_tex_ids.iter().enumerate() {
                let slot = base_slot + vi;
                if let Some(em) = self.vfx.emitters.iter().find(|e| e.id == eid) {
                    if let Some(ref tex) = em.custom_texture {
                        let tx = (slot % grid) * tile_px;
                        let ty = (slot / grid) * tile_px;
                        for py in 0..tile_px {
                            let v = (py as f32 + 0.5) / (tile_px as f32);
                            for px in 0..tile_px {
                                let u = (px as f32 + 0.5) / (tile_px as f32);
                                let c = tex.sample_bilinear(u, v);
                                let idx = ((ty + py) * atlas_w + (tx + px)) * 4;
                                atlas[idx] = c[0];
                                atlas[idx + 1] = c[1];
                                atlas[idx + 2] = c[2];
                                atlas[idx + 3] = c[3];
                            }
                        }
                        let u0 = (slot % grid) as f32 * inv_grid;
                        let v0 = (slot / grid) as f32 * inv_grid;
                        vfx_tex_rects.insert(eid, (u0, v0, inv_grid, inv_grid));
                    }
                }
            }
        }

        let mut out = Vec::new();
        for obj in &self.objects {
            if !self.is_effectively_visible(obj.id) || !obj.is_renderable_mesh() { continue; }
            let wm = self.object_world_mesh(obj, anim_time_sec);
            let wb = wm.bounds();
            let wb_size = wb.size();
            let wb_center = wb.center();
            let smooth_normals = if obj.smooth_shaded { Some(wm.compute_vertex_normals()) } else { None };
            let base = obj.material.base_color;
            let met = obj.material.metallic.clamp(0.0, 1.0);
            let rough = obj.material.roughness.clamp(0.05, 1.0);
            let ts = &obj.tex_settings;
            let is_sel_obj = self.selected_id == Some(obj.id);
            let tex_slot = if !uv_checker && obj.has_custom_texture {
                tex_obj_ids.iter().position(|&id| id == obj.id)
            } else {
                None
            };

            for (fi, face) in wm.faces.iter().enumerate() {
                if face.len() < 3 { continue; }
                let hflag = if is_sel_obj && edit_mode_active && selected_faces.contains(&fi) {
                    2.0f32
                } else if is_sel_obj && !edit_mode_active {
                    1.0f32
                } else {
                    0.0f32
                };
                for k in 1..(face.len() - 1) {
                    let a = face[0];
                    let b = face[k];
                    let c = face[k + 1];
                    let pa = wm.vertices[a];
                    let pb = wm.vertices[b];
                    let pc = wm.vertices[c];
                    let flat_n = (pb - pa).cross(pc - pa).normalize();
                    for (idx, mut p) in [(a, pa), (b, pb), (c, pc)] {
                        let mut n = match &smooth_normals {
                            Some(sn) => sn[idx],
                            None => flat_n,
                        };
                        let vc = wm.colors.get(idx).copied().unwrap_or(Color::WHITE);
                        let (mut cr, mut cg, mut cb) = (
                            (base.r * vc.r).clamp(0.0, 1.0),
                            (base.g * vc.g).clamp(0.0, 1.0),
                            (base.b * vc.b).clamp(0.0, 1.0),
                        );
                        let mut v_met = met;
                        let mut v_rough = rough;
                        let mesh_uv = wm.uvs.get(idx).copied().unwrap_or(crate::math::Vec2::ZERO);

                        // Category 2: Texture Coordinates
                        let coord_uv = match ts.coord_mode {
                            TextureCoordMode::Uv => mesh_uv,
                            TextureCoordMode::Generated => crate::math::Vec2::new(
                                (p.x - wb.min.x) / wb_size.x.max(1e-4),
                                (p.y - wb.min.y) / wb_size.y.max(1e-4),
                            ),
                            TextureCoordMode::Object => crate::math::Vec2::new(
                                (p.x - wb_center.x) * 0.5 + 0.5,
                                (p.z - wb_center.z) * 0.5 + 0.5,
                            ),
                            TextureCoordMode::Camera | TextureCoordMode::Window => crate::math::Vec2::new(
                                (p.x - wb_center.x) * 0.35 + 0.5,
                                (p.y - wb_center.y) * 0.35 + 0.5,
                            ),
                            TextureCoordMode::Normal => crate::math::Vec2::new(
                                n.x * 0.5 + 0.5,
                                n.y * 0.5 + 0.5,
                            ),
                            TextureCoordMode::Reflection => {
                                let view = Vec3::new(0.0, 0.35, 1.0).normalize();
                                let refl = view - n * (2.0 * view.dot(n));
                                crate::math::Vec2::new(refl.x * 0.5 + 0.5, refl.y * 0.5 + 0.5)
                            }
                            TextureCoordMode::Position => crate::math::Vec2::new(p.x * 0.5, p.z * 0.5),
                            TextureCoordMode::Geometry => crate::math::Vec2::new(
                                (p.x + p.z) * 0.35 + 0.5,
                                p.y * 0.35 + 0.5,
                            ),
                        };

                        // Category 3a: Image Projection (Flat / Box / Sphere / Tube)
                        let proj_uv = match ts.projection {
                            TextureProjection::Flat => coord_uv,
                            TextureProjection::Box => {
                                let (ax, ay, az) = (n.x.abs(), n.y.abs(), n.z.abs());
                                if ay >= ax && ay >= az {
                                    crate::math::Vec2::new(
                                        (p.x - wb.min.x) / wb_size.x.max(1e-4),
                                        (p.z - wb.min.z) / wb_size.z.max(1e-4),
                                    )
                                } else if ax >= az {
                                    crate::math::Vec2::new(
                                        (p.z - wb.min.z) / wb_size.z.max(1e-4),
                                        (p.y - wb.min.y) / wb_size.y.max(1e-4),
                                    )
                                } else {
                                    crate::math::Vec2::new(
                                        (p.x - wb.min.x) / wb_size.x.max(1e-4),
                                        (p.y - wb.min.y) / wb_size.y.max(1e-4),
                                    )
                                }
                            }
                            TextureProjection::Sphere => {
                                let d = (p - wb_center).normalize();
                                crate::math::Vec2::new(
                                    d.x.atan2(d.z) / (2.0 * std::f32::consts::PI) + 0.5,
                                    1.0 - d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI,
                                )
                            }
                            TextureProjection::Tube => {
                                let d = p - wb_center;
                                crate::math::Vec2::new(
                                    d.x.atan2(d.z) / (2.0 * std::f32::consts::PI) + 0.5,
                                    (p.y - wb.min.y) / wb_size.y.max(1e-4),
                                )
                            }
                        };

                        // Category 1 & 6: Mapping, Tiling, Transform & Wrap
                        let wrapped_uv = ts.transform_and_wrap_uv(proj_uv);
                        let uv = wrapped_uv.unwrap_or(crate::math::Vec2::ZERO);

                        // Category 7: Material Texture Properties (Bump, Displacement, Roughness, Metallic, AO, Emission, Specular)
                        if obj.has_custom_texture {
                            if let Some(wuv) = wrapped_uv {
                                let lum = obj.texture.luminance_at(wuv);
                                if ts.displacement_strength.abs() > 0.001 || ts.height_strength.abs() > 0.001 {
                                    let disp = (lum - 0.5) * (ts.displacement_strength + ts.height_strength * 0.5) * 0.25;
                                    p += n * disp;
                                }
                                if ts.bump_strength.abs() > 0.001 || ts.normal_strength.abs() > 0.001 {
                                    let eps = 1.0 / (obj.texture.width.max(16) as f32);
                                    let lx = obj.texture.luminance_at(crate::math::Vec2::new(wuv.x + eps, wuv.y)) - lum;
                                    let ly = obj.texture.luminance_at(crate::math::Vec2::new(wuv.x, wuv.y + eps)) - lum;
                                    let b_str = (ts.bump_strength + ts.normal_strength) * 1.4;
                                    n = (n + Vec3::new(lx * b_str, ly * b_str, 0.0)).normalize();
                                }
                                if ts.roughness_strength > 0.001 {
                                    v_rough = (v_rough * (1.0 - ts.roughness_strength) + lum * ts.roughness_strength).clamp(0.05, 1.0);
                                }
                                if ts.metallic_strength > 0.001 {
                                    v_met = (v_met * (1.0 - ts.metallic_strength) + lum * ts.metallic_strength).clamp(0.0, 1.0);
                                }
                                if ts.ao_strength > 0.001 {
                                    let ao = (1.0 - ts.ao_strength) + lum * ts.ao_strength;
                                    cr *= ao; cg *= ao; cb *= ao;
                                }
                                if ts.emission_strength > 0.001 {
                                    let tc = obj.texture.sample_bilinear(wuv);
                                    cr = (cr + tc.r * ts.emission_strength * 0.85).clamp(0.0, 1.0);
                                    cg = (cg + tc.g * ts.emission_strength * 0.85).clamp(0.0, 1.0);
                                    cb = (cb + tc.b * ts.emission_strength * 0.85).clamp(0.0, 1.0);
                                }
                                if ts.specular_strength != 0.5 {
                                    let spec_adj = (0.5 - ts.specular_strength) * 0.35;
                                    v_rough = (v_rough + spec_adj).clamp(0.05, 1.0);
                                }
                                if ts.base_color_strength < 0.999 {
                                    let mix = ts.base_color_strength.clamp(0.0, 1.0);
                                    cr = cr * (1.0 - mix) + mix;
                                    cg = cg * (1.0 - mix) + mix;
                                    cb = cb * (1.0 - mix) + mix;
                                }
                            }
                        }

                        // Category 10: Texture Display & Preview mode
                        match ts.preview_mode {
                            TexturePreviewMode::TexturePreview => {
                                v_rough = 0.92;
                                v_met = 0.0;
                            }
                            TexturePreviewMode::RenderedPreview => {
                                v_rough = (v_rough * 0.85).clamp(0.05, 1.0);
                            }
                            TexturePreviewMode::MaterialPreview => {}
                        }

                        let (out_u, out_v) = if let (Some(slot), Some(wuv)) = (tex_slot, wrapped_uv) {
                            let gx = (slot % grid) as f32;
                            let gy = (slot / grid) as f32;
                            let inv_g = 1.0 / (grid as f32);
                            let pad = 0.5 / (atlas_w as f32);
                            (
                                gx * inv_g + pad + wuv.x * (inv_g - 2.0 * pad),
                                gy * inv_g + pad + wuv.y * (inv_g - 2.0 * pad),
                            )
                        } else {
                            (-1.0f32, -1.0f32)
                        };
                        if uv_checker {
                            let cu = (uv.x * 8.0).floor() as i32;
                            let cv = (uv.y * 8.0).floor() as i32;
                            if ((cu + cv) & 1) == 0 {
                                cr = 0.90; cg = 0.92; cb = 0.96;
                            } else {
                                cr = 0.20; cg = 0.48; cb = 0.88;
                            }
                        } else if obj.material.shader != crate::material::ProceduralShader::Solid {
                            let (scol, sr, sm) = obj.material.shader.sample(
                                p, uv, obj.material.shader_scale,
                                Color::rgb(cr, cg, cb), v_rough, v_met,
                            );
                            cr = scol.r; cg = scol.g; cb = scol.b;
                            v_rough = sr; v_met = sm;
                        }
                        if obj.material.emissive.r > 0.01 || obj.material.emissive.g > 0.01 || obj.material.emissive.b > 0.01 {
                            cr = (cr + obj.material.emissive.r * 0.85).clamp(0.0, 1.0);
                            cg = (cg + obj.material.emissive.g * 0.85).clamp(0.0, 1.0);
                            cb = (cb + obj.material.emissive.b * 0.85).clamp(0.0, 1.0);
                        }
                        out.extend_from_slice(&[
                            p.x, p.y, p.z,
                            n.x, n.y, n.z,
                            cr, cg, cb,
                            v_met,
                            v_rough,
                            hflag,
                            out_u,
                            out_v,
                        ]);
                    }
                }
            }
        }
        (out, atlas, atlas_w as u32, atlas_h as u32, vfx_tex_rects)
    }
}
