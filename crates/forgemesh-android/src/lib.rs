//! ForgeMesh Studio v1.3.0 — Pure-Rust Blender + Film Animator Mobile 3D Engine Bridge.
//!
//! Features:
//! - Live Explorer / Scene Hierarchy JSON (select, visibility, rename, transform, PBR material).
//! - Real Per-Element Edit Mode Selection (Vertex / Edge / Face raycast picking + targeted Extrude/Inset/Bevel/Delete/Move).
//! - Draggable 3D Axis-Constrained Transform Gizmos (X / Y / Z arrows with screen-space hit-testing & yellow highlight).
//! - Film Animator Editor: Keyframe Timeline & Dopesheet (1..120, 24/30/60 FPS), Auto-Keying, Bezier/Linear/Step/Bounce Easing,
//!   Film Camera Keyframe Track, Onion Skinning ghost wireframes, Quick Film Presets (Turntable, Bounce, Float).
//! - Real Animated Exports: Binary glTF 2.0 (.glb with animations), Autodesk FBX 7.4 (.fbx AnimationCurve), Pixar USD (.usda timeSamples).
//! - Full Gauntlet integration test suite covering every command, mode, modifier, animation, and export format.

pub mod wgpu_renderer;
mod mini_json;
pub mod native_exec;

use forgemesh_core::cad::{self, BooleanOp, Modifier};
use forgemesh_core::io;
use forgemesh_core::material;
use forgemesh_core::math::{Color, Vec3};
use forgemesh_core::poly_ops::{self, Axis};
use forgemesh_core::primitives;
use forgemesh_core::registry::{dispatch, EditorAction};
use forgemesh_core::render::{self, OrbitCamera, RenderOptions};
use forgemesh_core::scene::{look_at_euler_deg, EditMode, LightKind, ObjectKind, Scene, SceneLighting};
use forgemesh_core::sculpt::{self, SculptBrush, SculptBrushKind};
use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::ffi::c_void;
use std::os::raw::c_char;
use crate::wgpu_renderer::WgpuRendererHost;
use std::slice;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug)]
pub(crate) struct TransformTween {
    pub obj_id: u64,
    pub from_pos: Vec3,
    pub to_pos: Vec3,
    pub from_rot: Vec3,
    pub to_rot: Vec3,
    pub from_scale: Vec3,
    pub to_scale: Vec3,
    pub elapsed: f32,
    pub duration: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GizmoHandle {
    MoveX, MoveY, MoveZ,
    MoveXY, MoveXZ, MoveYZ,
    MoveFree,
    RotateX, RotateY, RotateZ,
    RotateView,
    ScaleX, ScaleY, ScaleZ,
    ScaleXY, ScaleXZ, ScaleYZ,
    ScaleUniform,
}

pub(crate) struct AppState {
    pub(crate) scene: Scene,
    pub(crate) camera: OrbitCamera,
    pub(crate) camera_pov_mode: bool,
    workspace_mode: String, // "object", "edit", "sculpt", "voxel", "paint", "animate", "rig", "render"
    sub_select_mode: String, // "face", "edge", "vert"
    active_tool: String,
    shading_mode: i32, // 0=Solid PBR, 1=MatCap Clay, 2=Wireframe, 3=X-Ray
    selected_faces: HashSet<usize>,
    selected_verts: HashSet<usize>,
    selected_bone: Option<usize>,
    uv_checker: bool,
    knife_strokes: Vec<(Vec<Vec3>, Vec3)>,
    knife_hover_pt: Option<Vec3>,
    knife_hover_edge: Option<(Vec3, Vec3)>,
    knife_hover_snapped: bool,
    knife_chain_open: bool,
    knife_mid_snap: bool,
    knife_axis_lock: Option<u8>,
    knife_angle_snap: bool,
    knife_cut_through: bool,
    ik_cycle: usize,
    gizmo_axis_lock: Option<GizmoHandle>,
    last_touch_ndc: Option<(f32, f32)>,
    last_gizmo_cam_dist: f32,
    last_gizmo_cam_yaw: f32,
    last_gizmo_cam_pitch: f32,
    gizmo_generation: u64,
    paint_color: Color,
    brush_radius: f32,
    symmetry_x: bool,
    anim_playing: bool,
    anim_time: f32,
    pub physics_live: bool,
    last_vertex_buf: Vec<f32>,
    last_atlas_rgba: Vec<u8>,
    last_atlas_w: u32,
    last_atlas_h: u32,
    last_wire_buf: Vec<f32>,
    last_sel_overlay_buf: Vec<f32>,
    last_edit_points_buf: Vec<f32>,
    last_gizmo_buf: Vec<f32>,
    last_gizmo_solid_buf: Vec<f32>,
    last_export_buf: Vec<u8>,
    scene_generation: u64,
    wireframe_overlay: bool,
    pub(crate) ai_live_watch: bool,
    pub(crate) active_tweens: Vec<TransformTween>,
}

static APP: OnceLock<Mutex<AppState>> = OnceLock::new();
static RENDERER: OnceLock<Mutex<Option<WgpuRendererHost>>> = OnceLock::new();

fn renderer_slot() -> &'static Mutex<Option<WgpuRendererHost>> {
    RENDERER.get_or_init(|| Mutex::new(None))
}

fn default_blender_camera() -> OrbitCamera {
    OrbitCamera {
        yaw_deg: 38.0,
        pitch_deg: 26.0,
        distance: 4.8,
        target: Vec3::ZERO,
        fov_deg: 42.0,
    }
}

pub(crate) fn state() -> &'static Mutex<AppState> {
    APP.get_or_init(|| {
        let mut st = AppState {
            scene: Scene::new(),
            camera: default_blender_camera(),
            camera_pov_mode: false,
            workspace_mode: "object".into(),
            sub_select_mode: "face".into(),
            active_tool: "select".into(),
            shading_mode: 0,
            selected_faces: HashSet::new(),
            selected_verts: HashSet::new(),
            selected_bone: None,
            uv_checker: false,
            knife_strokes: Vec::new(),
            knife_hover_pt: None,
            knife_hover_edge: None,
            knife_hover_snapped: false,
            knife_chain_open: false,
            knife_mid_snap: false,
            knife_axis_lock: None,
            knife_angle_snap: false,
            knife_cut_through: false,
            ik_cycle: 0,
            gizmo_axis_lock: None,
            last_touch_ndc: None,
            last_gizmo_cam_dist: 4.8,
            last_gizmo_cam_yaw: 38.0,
            last_gizmo_cam_pitch: 26.0,
            gizmo_generation: 0,
            paint_color: Color::rgb(0.92, 0.94, 0.96),
            brush_radius: 0.48,
            symmetry_x: true,
            anim_playing: false,
            anim_time: 0.0,
            physics_live: false,
            last_vertex_buf: Vec::new(),
            last_atlas_rgba: vec![255, 255, 255, 255],
            last_atlas_w: 1,
            last_atlas_h: 1,
            last_wire_buf: Vec::new(),
            last_sel_overlay_buf: Vec::new(),
            last_edit_points_buf: Vec::new(),
            last_gizmo_buf: Vec::new(),
            last_gizmo_solid_buf: Vec::new(),
            last_export_buf: Vec::new(),
            scene_generation: 0,
            wireframe_overlay: false,
            ai_live_watch: true,
            active_tweens: Vec::new(),
        };
        st.reset_to_default_cube();
        Mutex::new(st)
    })
}

pub(crate) fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

impl AppState {
    fn reset_to_default_cube(&mut self) {
        self.scene = Scene::new();
        self.camera = default_blender_camera();
        self.camera_pov_mode = false;
        self.workspace_mode = "object".into();
        self.sub_select_mode = "face".into();
        self.active_tool = "select".into();
        self.selected_faces.clear();
        self.selected_verts.clear();
        self.gizmo_axis_lock = None;
        self.anim_playing = false;
        self.anim_time = 0.0;
        let id = self.scene.add_object("Cube", primitives::cube(1.6));
        if let Some(o) = self.scene.objects.iter_mut().find(|x| x.id == id) {
            o.material.base_color = Color::rgb(0.76, 0.80, 0.85);
            o.material.metallic = 0.08;
            o.material.roughness = 0.45;
            o.smooth_shaded = false;
        }
        // Blender-style default scene objects: movable/animatable Camera + 3-point Light rig
        let _cam_id = self.scene.add_camera("Camera", Vec3::new(4.2, 2.8, 4.4), Some(Vec3::new(0.0, 0.2, 0.0)), 45.0);
        let _sun_id = self.scene.add_light_object("Key Sun", LightKind::Sun, Vec3::new(3.2, 4.6, 3.0), Color::rgb(1.0, 0.96, 0.91), 2.85);
        let _fill_id = self.scene.add_light_object("Fill Point", LightKind::Point, Vec3::new(-4.2, 2.4, -2.5), Color::rgb(0.76, 0.86, 1.0), 1.35);
        let _rim_id = self.scene.add_light_object("Rim Spot", LightKind::Spot, Vec3::new(-1.2, 3.2, -4.5), Color::rgb(0.88, 0.94, 1.0), 1.45);
        self.scene.select_single(id);
        self.scene.sync_lights_from_objects();
        self.rebuild_buffers();
    }

    pub(crate) fn effective_view_proj(&self, aspect: f32) -> (forgemesh_core::math::Mat4, Vec3, Vec3, Vec3, f32) {
        let a = aspect.max(0.1);
        if self.camera_pov_mode {
            if let Some(res) = self.scene.active_camera_view_proj(a) {
                return res;
            }
        }
        let eye = self.camera.eye();
        let fwd = (self.camera.target - eye).normalize();
        let right = fwd.cross(Vec3::Y).normalize();
        let up = right.cross(fwd).normalize();
        (self.camera.view_proj(a), eye, fwd, up, self.camera.fov_deg)
    }

    fn clear_sub_selection(&mut self) {
        self.selected_faces.clear();
        self.selected_verts.clear();
    }

    fn prune_sub_selection(&mut self) {
        if let Some(obj) = self.scene.selected() {
            let nf = obj.mesh.faces.len();
            let nv = obj.mesh.vertices.len();
            self.selected_faces.retain(|&fi| fi < nf);
            self.selected_verts.retain(|&vi| vi < nv);
        } else {
            self.clear_sub_selection();
        }
    }

    fn auto_key_selected_if_enabled(&mut self) {
        if !self.scene.timeline.auto_key {
            return;
        }
        let frame = self.scene.timeline.current_frame.round() as i32;
        let easing = self.scene.timeline.default_easing;
        if let Some(obj) = self.scene.selected_mut() {
            let tr = obj.transform.clone();
            obj.anim_track.insert_or_update(frame, &tr, easing);
        }
    }

    fn evaluate_timeline_frame(&mut self, frame: f32) {
        let clamped = frame.clamp(
            self.scene.timeline.start_frame as f32,
            self.scene.timeline.end_frame as f32,
        );
        self.scene.evaluate_frame(clamped);
        let fps = self.scene.timeline.fps.max(1.0);
        self.anim_time = (clamped - self.scene.timeline.start_frame as f32) / fps;
        if self.scene.timeline.cam_track_enabled {
            if let Some(cam) = self.scene.timeline.camera_track.sample(clamped) {
                self.camera = cam;
            }
        }
    }

    pub(crate) fn set_active_tool(&mut self, tool: &str) {
        self.active_tool = tool.to_string();
        self.gizmo_axis_lock = None;
    }

    pub(crate) fn start_transform_tween(
        &mut self,
        obj_id: u64,
        from_pos: Vec3,
        from_rot: Vec3,
        from_scale: Vec3,
        to_pos: Vec3,
        to_rot: Vec3,
        to_scale: Vec3,
        duration: f32,
    ) {
        if !self.ai_live_watch || duration <= 0.001 {
            return;
        }
        let changed = (to_pos - from_pos).length() > 1e-4
            || (to_rot - from_rot).length() > 1e-3
            || (to_scale - from_scale).length() > 1e-4;
        if !changed {
            return;
        }
        self.active_tweens.retain(|t| t.obj_id != obj_id);
        if let Some(obj) = self.scene.objects.iter_mut().find(|o| o.id == obj_id) {
            obj.transform.position = from_pos;
            obj.transform.rotation_deg = from_rot;
            obj.transform.scale = from_scale;
        }
        self.active_tweens.push(TransformTween {
            obj_id,
            from_pos,
            to_pos,
            from_rot,
            to_rot,
            from_scale,
            to_scale,
            elapsed: 0.0,
            duration: duration.clamp(0.05, 1.0),
        });
        self.rebuild_buffers();
    }

    pub(crate) fn start_spawn_pop_tween(&mut self, obj_id: u64, duration: f32) {
        if !self.ai_live_watch || duration <= 0.001 {
            return;
        }
        let target = match self.scene.objects.iter().find(|o| o.id == obj_id) {
            Some(o) => (o.transform.position, o.transform.rotation_deg, o.transform.scale),
            None => return,
        };
        let start_scale = Vec3::new(
            (target.2.x * 0.08).max(0.02),
            (target.2.y * 0.08).max(0.02),
            (target.2.z * 0.08).max(0.02),
        );
        self.start_transform_tween(
            obj_id,
            target.0,
            target.1,
            start_scale,
            target.0,
            target.1,
            target.2,
            duration,
        );
    }

    pub(crate) fn step_tweens(&mut self, dt_sec: f32) -> bool {
        if self.active_tweens.is_empty() {
            return false;
        }
        let dt = dt_sec.clamp(0.0, 0.1);
        let mut finished_ids = Vec::new();
        for tw in &mut self.active_tweens {
            tw.elapsed += dt;
            let raw_t = (tw.elapsed / tw.duration).clamp(0.0, 1.0);
            let u = 1.0 - (1.0 - raw_t).powi(3);
            if let Some(obj) = self.scene.objects.iter_mut().find(|o| o.id == tw.obj_id) {
                obj.transform.position = tw.from_pos + (tw.to_pos - tw.from_pos) * u;
                obj.transform.rotation_deg = tw.from_rot + (tw.to_rot - tw.from_rot) * u;
                obj.transform.scale = tw.from_scale + (tw.to_scale - tw.from_scale) * u;
            }
            if raw_t >= 1.0 {
                finished_ids.push(tw.obj_id);
            }
        }
        if !finished_ids.is_empty() {
            self.active_tweens.retain(|t| !finished_ids.contains(&t.obj_id));
        }
        self.rebuild_buffers();
        true
    }

    pub(crate) fn finish_all_tweens(&mut self) {
        if self.active_tweens.is_empty() {
            return;
        }
        let tweens = std::mem::take(&mut self.active_tweens);
        for tw in tweens {
            if let Some(obj) = self.scene.objects.iter_mut().find(|o| o.id == tw.obj_id) {
                obj.transform.position = tw.to_pos;
                obj.transform.rotation_deg = tw.to_rot;
                obj.transform.scale = tw.to_scale;
            }
        }
        self.rebuild_buffers();
    }

    fn gizmo_origin(&self, anim_t: Option<f32>) -> Option<Vec3> {
        let obj = self.scene.selected()?;
        if !obj.visible { return None; }
        if self.workspace_mode == "rig" && !obj.skeleton.bones.is_empty() {
            let bi = self.selected_bone.unwrap_or(0).min(obj.skeleton.bones.len() - 1);
            let segs = obj.skeleton.posed_segments(None);
            if let Some(&(h, tl)) = segs.get(bi) {
                let m = obj.transform.matrix();
                return Some(if self.active_tool == "move" || self.active_tool == "gizmo" { m.transform_point(tl) } else { m.transform_point(h) });
            }
        }
        if !obj.is_renderable_mesh() {
            return Some(self.scene.world_matrix_of(obj.id).transform_point(Vec3::ZERO));
        }
        let wm = self.scene.object_world_mesh(obj, anim_t);
        if self.workspace_mode == "edit" {
            let mut sum = Vec3::ZERO;
            let mut count = 0usize;
            if !self.selected_verts.is_empty() {
                for &vi in &self.selected_verts {
                    if let Some(&v) = wm.vertices.get(vi) {
                        sum += v;
                        count += 1;
                    }
                }
            } else if !self.selected_faces.is_empty() {
                for &fi in &self.selected_faces {
                    if fi < wm.faces.len() {
                        sum += wm.face_center(fi);
                        count += 1;
                    }
                }
            }
            if count > 0 {
                return Some(sum * (1.0 / count as f32));
            }
        }
        Some(wm.bounds().center())
    }

    fn world_to_local_point(m: &forgemesh_core::math::Mat4, p: Vec3) -> Vec3 {
        let tx = m.m[3][0]; let ty = m.m[3][1]; let tz = m.m[3][2];
        let rx = p.x - tx; let ry = p.y - ty; let rz = p.z - tz;
        let a00 = m.m[0][0]; let a10 = m.m[0][1]; let a20 = m.m[0][2];
        let a01 = m.m[1][0]; let a11 = m.m[1][1]; let a21 = m.m[1][2];
        let a02 = m.m[2][0]; let a12 = m.m[2][1]; let a22 = m.m[2][2];
        let c00 = a11 * a22 - a12 * a21;
        let c01 = -(a10 * a22 - a12 * a20);
        let c02 = a10 * a21 - a11 * a20;
        let det = a00 * c00 + a01 * c01 + a02 * c02;
        if det.abs() < 1e-7 { return Vec3::new(rx, ry, rz); }
        let inv = 1.0 / det;
        let c10 = -(a01 * a22 - a02 * a21);
        let c11 = a00 * a22 - a02 * a20;
        let c12 = -(a00 * a21 - a01 * a20);
        let c20 = a01 * a12 - a02 * a11;
        let c21 = -(a00 * a12 - a02 * a10);
        let c22 = a00 * a11 - a01 * a10;
        Vec3::new(
            (c00 * rx + c10 * ry + c20 * rz) * inv,
            (c01 * rx + c11 * ry + c21 * rz) * inv,
            (c02 * rx + c12 * ry + c22 * rz) * inv,
        )
    }

    fn world_to_local_dir(m: &forgemesh_core::math::Mat4, d: Vec3) -> Vec3 {
        let p0 = Self::world_to_local_point(m, Vec3::ZERO);
        let p1 = Self::world_to_local_point(m, d);
        (p1 - p0).normalize()
    }

    fn reset_knife_state(&mut self) {
        self.knife_strokes.clear();
        self.knife_hover_pt = None;
        self.knife_hover_edge = None;
        self.knife_hover_snapped = false;
        self.knife_chain_open = false;
        self.knife_mid_snap = false;
        self.knife_axis_lock = None;
        self.knife_angle_snap = false;
        self.knife_cut_through = false;
    }

    fn snap_knife_point(
        mesh: &forgemesh_core::mesh::Mesh,
        hit_face: Option<usize>,
        raw_local: Vec3,
        prev_anchor: Option<Vec3>,
        chain_start: Option<Vec3>,
        mid_snap: bool,
        axis_lock: Option<u8>,
        angle_snap: bool,
        cam_right_local: Vec3,
        cam_up_local: Vec3,
    ) -> (Vec3, Option<(Vec3, Vec3)>, bool) {
        let mut pt = raw_local;
        let mut snapped_edge: Option<(Vec3, Vec3)> = None;
        let mut snapped = false;

        // 1. Axis constraint (X / Y / Z) or Viewport Angle Snap (30 deg increments)
        if let Some(prev) = prev_anchor {
            if let Some(ax) = axis_lock {
                pt = match ax {
                    0 => Vec3::new(pt.x, prev.y, prev.z),
                    1 => Vec3::new(prev.x, pt.y, prev.z),
                    _ => Vec3::new(prev.x, prev.y, pt.z),
                };
            } else if angle_snap {
                let d = pt - prev;
                let rx = d.dot(cam_right_local);
                let ry = d.dot(cam_up_local);
                let len = (rx * rx + ry * ry).sqrt();
                if len > 1e-4 {
                    let step = std::f32::consts::PI / 6.0; // 30 deg increments (0, 30, 60, 90...)
                    let ang = (ry.atan2(rx) / step).round() * step;
                    let nx = ang.cos() * len;
                    let ny = ang.sin() * len;
                    let depth = d - cam_right_local * rx - cam_up_local * ry;
                    pt = prev + cam_right_local * nx + cam_up_local * ny + depth;
                }
            }
        }

        // 2. Vertex / Edge / Midpoint snap on the hit face (just like Blender K + Shift)
        if let Some(fi) = hit_face {
            if let Some(face) = mesh.faces.get(fi) {
                if face.len() >= 3 {
                    // Find nearest edge on this face
                    let mut best_edge_d = f32::MAX;
                    let mut best_edge_pts = (Vec3::ZERO, Vec3::ZERO);
                    let mut best_edge_proj = pt;
                    for i in 0..face.len() {
                        let va = mesh.vertices[face[i]];
                        let vb = mesh.vertices[face[(i + 1) % face.len()]];
                        let ab = vb - va;
                        let ab2 = ab.dot(ab);
                        let t = if ab2 > 1e-8 { ((pt - va).dot(ab) / ab2).clamp(0.0, 1.0) } else { 0.5 };
                        let proj = va + ab * t;
                        let d = (pt - proj).length();
                        if d < best_edge_d {
                            best_edge_d = d;
                            best_edge_pts = (va, vb);
                            best_edge_proj = proj;
                        }
                    }

                    if mid_snap {
                        // Blender Shift: snap strictly to exact midpoint of nearest edge + highlight edge yellow
                        pt = (best_edge_pts.0 + best_edge_pts.1) * 0.5;
                        snapped_edge = Some(best_edge_pts);
                        snapped = true;
                    } else if axis_lock.is_none() && !angle_snap {
                        // Auto vertex snap, then edge snap
                        let mut best_v_d = f32::MAX;
                        let mut best_v = pt;
                        for &vi in face {
                            let v = mesh.vertices[vi];
                            let d = (pt - v).length();
                            if d < best_v_d { best_v_d = d; best_v = v; }
                        }
                        if best_v_d < 0.14 {
                            pt = best_v;
                            snapped = true;
                        } else if best_edge_d < 0.12 {
                            pt = best_edge_proj;
                            snapped_edge = Some(best_edge_pts);
                            snapped = true;
                        }
                    }
                }
            }
        }
        // 3. Snap to start point of current cut chain so closed custom shapes snap shut cleanly
        if let Some(start_p) = chain_start {
            if (pt - start_p).length() < 0.16 {
                pt = start_p;
                snapped = true;
            }
        }
        (pt, snapped_edge, snapped)
    }

    pub(crate) fn rebuild_buffers(&mut self) {
        self.scene.sync_lights_from_objects();
        self.prune_sub_selection();
        let t = if self.anim_playing { Some(self.anim_time) } else { None };
        let is_edit = self.workspace_mode == "edit";

        // 1. 14-float PBR vertex buffer + 2D Albedo Texture Atlas + Live VFX Particle Billboards
        let (mut vbuf, atlas_rgba, atlas_w, atlas_h, vfx_tex_rects) = self.scene.build_gl_pbr_vertex_buffer_with_atlas_and_vfx(t, is_edit, &self.selected_faces, self.uv_checker);
        if self.scene.vfx.total_particles() > 0 {
            let eye = self.camera.eye();
            let fwd = (self.camera.target - eye).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd).normalize();
            self.scene.vfx.append_billboard_vertices_with_atlas(right, up, &vfx_tex_rects, &mut vbuf);
        }
        self.last_vertex_buf = vbuf;
        self.last_atlas_rgba = atlas_rgba;
        self.last_atlas_w = atlas_w;
        self.last_atlas_h = atlas_h;

        // 2. Full wireframe buffer
        let mut wire = Vec::new();
        for obj in &self.scene.objects {
            if !self.scene.is_effectively_visible(obj.id) { continue; }
            let wm = self.scene.object_world_mesh(obj, t);
            let is_sel = self.scene.is_selected(obj.id);
            let (r, g, b) = if is_sel { (0.95, 0.96, 1.0) } else { (0.34, 0.37, 0.42) };
            for (a, b_idx) in wm.unique_edges() {
                let va = wm.vertices[a];
                let vb = wm.vertices[b_idx];
                wire.extend_from_slice(&[va.x, va.y, va.z, r, g, b, vb.x, vb.y, vb.z, r, g, b]);
            }
        }
        self.last_wire_buf = wire;

        // 3. Blender-Orange Selection Overlay + Onion Skinning Ghost Wireframes
        let mut sel_ov = Vec::new();
        let mut edit_pts = Vec::new();
        if let Some(obj) = self.scene.selected() {
            if obj.visible {
                let wm = self.scene.object_world_mesh(obj, t);
                if is_edit {
                    for (fi, face) in wm.faces.iter().enumerate() {
                        let sel_f = self.selected_faces.contains(&fi);
                        let (r, g, b) = if sel_f { (1.0, 0.58, 0.14) } else { (0.14, 0.15, 0.18) };
                        for k in 0..face.len() {
                            let va = wm.vertices[face[k]];
                            let vb = wm.vertices[face[(k + 1) % face.len()]];
                            sel_ov.extend_from_slice(&[va.x, va.y, va.z, r, g, b, vb.x, vb.y, vb.z, r, g, b]);
                        }
                    }
                    if self.sub_select_mode == "edge" && !self.selected_verts.is_empty() {
                        for (a, b_idx) in wm.unique_edges() {
                            if self.selected_verts.contains(&a) && self.selected_verts.contains(&b_idx) {
                                let va = wm.vertices[a];
                                let vb = wm.vertices[b_idx];
                                sel_ov.extend_from_slice(&[va.x, va.y, va.z, 1.0, 0.62, 0.16, vb.x, vb.y, vb.z, 1.0, 0.62, 0.16]);
                            }
                        }
                    }
                    if self.sub_select_mode == "vert" || self.sub_select_mode == "edge" {
                        for (vi, &v) in wm.vertices.iter().enumerate() {
                            let is_sv = self.selected_verts.contains(&vi);
                            let (r, g, b) = if is_sv { (1.0, 0.60, 0.12) } else { (0.72, 0.75, 0.80) };
                            edit_pts.extend_from_slice(&[v.x, v.y, v.z, r, g, b]);
                        }
                    }
                } else {
                    for (a, b_idx) in wm.unique_edges() {
                        let va = wm.vertices[a];
                        let vb = wm.vertices[b_idx];
                        sel_ov.extend_from_slice(&[va.x, va.y, va.z, 1.0, 0.58, 0.16, vb.x, vb.y, vb.z, 1.0, 0.58, 0.16]);
                    }
                }

                // Film Animator Onion Skinning: ghost wireframes of prev (cyan) & next (emerald) keyframe poses
                if self.scene.timeline.onion_skin && !obj.anim_track.keyframes.is_empty() {
                    let cur_i = self.scene.timeline.current_frame.round() as i32;
                    let edges = obj.mesh.unique_edges();
                    if let Some(prev_f) = obj.anim_track.prev_key(cur_i) {
                        if let Some(tr) = obj.anim_track.sample(prev_f as f32) {
                            let ghost = obj.mesh.transformed(tr.matrix());
                            for &(a, b_idx) in &edges {
                                let va = ghost.vertices[a];
                                let vb = ghost.vertices[b_idx];
                                sel_ov.extend_from_slice(&[va.x, va.y, va.z, 0.22, 0.78, 0.96, vb.x, vb.y, vb.z, 0.22, 0.78, 0.96]);
                            }
                        }
                    }
                    if let Some(next_f) = obj.anim_track.next_key(cur_i) {
                        if let Some(tr) = obj.anim_track.sample(next_f as f32) {
                            let ghost = obj.mesh.transformed(tr.matrix());
                            for &(a, b_idx) in &edges {
                                let va = ghost.vertices[a];
                                let vb = ghost.vertices[b_idx];
                                sel_ov.extend_from_slice(&[va.x, va.y, va.z, 0.26, 0.92, 0.56, vb.x, vb.y, vb.z, 0.26, 0.92, 0.56]);
                            }
                        }
                    }
                }
            }
        }
        // Multi-select outlines for additional selected objects
        if !is_edit {
            for obj in &self.scene.objects {
                if !self.scene.is_effectively_visible(obj.id) || self.scene.selected_id == Some(obj.id) || !self.scene.is_selected(obj.id) {
                    continue;
                }
                let wm = self.scene.object_world_mesh(obj, t);
                for (a, b_idx) in wm.unique_edges() {
                    let va = wm.vertices[a];
                    let vb = wm.vertices[b_idx];
                    sel_ov.extend_from_slice(&[va.x, va.y, va.z, 1.0, 0.74, 0.28, vb.x, vb.y, vb.z, 1.0, 0.74, 0.28]);
                }
            }
        }
        // 3D Viewport Camera Frustum & Movable Light Object Gizmos
        let active_cam_id = self.scene.active_camera_object().map(|c| c.id);
        for obj in &self.scene.objects {
            if !self.scene.is_effectively_visible(obj.id) { continue; }
            let is_sel = self.scene.is_selected(obj.id);
            let wm = self.scene.world_matrix_of(obj.id);
            match obj.kind {
                ObjectKind::Camera => {
                    // Hide the active camera's own wireframe when viewing through its POV
                    if self.camera_pov_mode && active_cam_id == Some(obj.id) {
                        continue;
                    }
                    let (r, g, b) = if is_sel {
                        (1.0, 0.72, 0.18)
                    } else if active_cam_id == Some(obj.id) {
                        (0.76, 0.90, 1.0)
                    } else {
                        (0.58, 0.62, 0.68)
                    };
                    let o = wm.transform_point(Vec3::ZERO);
                    let tl = wm.transform_point(Vec3::new(-0.42, 0.28, -0.68));
                    let tr = wm.transform_point(Vec3::new(0.42, 0.28, -0.68));
                    let br = wm.transform_point(Vec3::new(0.42, -0.28, -0.68));
                    let bl = wm.transform_point(Vec3::new(-0.42, -0.28, -0.68));
                    let up_tip = wm.transform_point(Vec3::new(0.0, 0.48, -0.68));
                    let up_l = wm.transform_point(Vec3::new(-0.18, 0.31, -0.68));
                    let up_r = wm.transform_point(Vec3::new(0.18, 0.31, -0.68));
                    let segs = [
                        (o, tl), (o, tr), (o, br), (o, bl),
                        (tl, tr), (tr, br), (br, bl), (bl, tl),
                        (up_l, up_r), (up_r, up_tip), (up_tip, up_l),
                    ];
                    for (va, vb) in segs {
                        sel_ov.extend_from_slice(&[va.x, va.y, va.z, r, g, b, vb.x, vb.y, vb.z, r, g, b]);
                    }
                }
                ObjectKind::Light(lkind) => {
                    let p = wm.transform_point(Vec3::ZERO);
                    let c = obj.material.base_color;
                    let (r, g, b) = if is_sel {
                        (1.0, 0.72, 0.18)
                    } else {
                        ((c.r * 0.85 + 0.15).min(1.0), (c.g * 0.85 + 0.15).min(1.0), (c.b * 0.85 + 0.15).min(1.0))
                    };
                    let s = if is_sel { 0.28 } else { 0.22 };
                    let pts = [
                        p + Vec3::new(s, 0.0, 0.0), p + Vec3::new(-s, 0.0, 0.0),
                        p + Vec3::new(0.0, s, 0.0), p + Vec3::new(0.0, -s, 0.0),
                        p + Vec3::new(0.0, 0.0, s), p + Vec3::new(0.0, 0.0, -s),
                    ];
                    let edges = [(0,2),(0,3),(1,2),(1,3),(4,2),(4,3),(5,2),(5,3),(0,4),(4,1),(1,5),(5,0)];
                    for (ia, ib) in edges {
                        let va = pts[ia];
                        let vb = pts[ib];
                        sel_ov.extend_from_slice(&[va.x, va.y, va.z, r, g, b, vb.x, vb.y, vb.z, r, g, b]);
                    }
                    if matches!(lkind, LightKind::Sun | LightKind::Spot) {
                        let fwd = (wm.transform_point(Vec3::new(0.0, 0.0, -1.0)) - p).normalize();
                        let tip = p + fwd * 1.0;
                        sel_ov.extend_from_slice(&[p.x, p.y, p.z, r, g, b, tip.x, tip.y, tip.z, r, g, b]);
                    }
                }
                ObjectKind::Mesh | ObjectKind::Group => {}
            }
        }
        self.last_sel_overlay_buf = sel_ov;
        self.last_edit_points_buf = edit_pts;

        // 4. Studio 3D Solid Transform Gizmos (Thick Cylinders, Solid Cones, Torus Rings, Scale Cubes, Planar Handles & Unified Gizmo)
        let mut gizmo = Vec::new();
        self.rebuild_gizmo_solid_buf(t);
        // 4b. Blender-Style 3D Knife Preview: magenta cuts, orange anchor square, green snap square, yellow edge & X/Y/Z/Angle guides
        if self.active_tool == "knife" || !self.knife_strokes.is_empty() {
            if let Some(obj) = self.scene.selected() {
                let m = obj.transform.matrix();
                let eye = self.camera.eye();
                let cam_fwd = (self.camera.target - eye).normalize();
                let cam_right = cam_fwd.cross(Vec3::Y).normalize();
                let cam_up = cam_right.cross(cam_fwd).normalize();
                let sq = (self.camera.distance * 0.011).clamp(0.028, 0.085);

                let draw_square = |buf: &mut Vec<f32>, wp: Vec3, r: f32, g: f32, b: f32, s: f32| {
                    let c = wp + (eye - wp).normalize() * 0.010;
                    let c0 = c - cam_right * s - cam_up * s;
                    let c1 = c + cam_right * s - cam_up * s;
                    let c2 = c + cam_right * s + cam_up * s;
                    let c3 = c - cam_right * s + cam_up * s;
                    for (p, q) in [(c0, c1), (c1, c2), (c2, c3), (c3, c0)] {
                        buf.extend_from_slice(&[p.x, p.y, p.z, r, g, b, q.x, q.y, q.z, r, g, b]);
                    }
                };

                // Highlighted yellow snapped edge (Blender Shift/Mid or Edge snap)
                if let Some((ea, eb)) = self.knife_hover_edge {
                    let wa = m.transform_point(ea);
                    let wb = m.transform_point(eb);
                    let ba = wa + (eye - wa).normalize() * 0.009;
                    let bb = wb + (eye - wb).normalize() * 0.009;
                    gizmo.extend_from_slice(&[
                        ba.x, ba.y, ba.z, 1.0, 0.92, 0.16,
                        bb.x, bb.y, bb.z, 1.0, 0.92, 0.16,
                    ]);
                }

                // Placed cut chains in crisp Blender magenta-red
                for (ci, (pts, _)) in self.knife_strokes.iter().enumerate() {
                    for win in pts.windows(2) {
                        let wa = m.transform_point(win[0]);
                        let wb = m.transform_point(win[1]);
                        let ba = wa + (eye - wa).normalize() * 0.007;
                        let bb = wb + (eye - wb).normalize() * 0.007;
                        gizmo.extend_from_slice(&[
                            ba.x, ba.y, ba.z, 0.95, 0.22, 0.42,
                            bb.x, bb.y, bb.z, 0.95, 0.22, 0.42,
                        ]);
                    }
                    let is_last_chain = ci + 1 == self.knife_strokes.len();
                    for (pi, &lp) in pts.iter().enumerate() {
                        let wp = m.transform_point(lp);
                        let is_active_anchor = is_last_chain && self.knife_chain_open && pi + 1 == pts.len();
                        if is_active_anchor {
                            // Blender orange active cut vertex square
                            draw_square(&mut gizmo, wp, 1.0, 0.56, 0.10, sq * 1.15);
                        } else {
                            // Crisp red-magenta placed vertex square
                            draw_square(&mut gizmo, wp, 0.98, 0.24, 0.36, sq * 0.65);
                        }
                    }
                }

                // Active anchor -> live finger hover rubber-band line + axis/angle guide line + green snap square
                let active_anchor = if self.knife_chain_open {
                    self.knife_strokes.last().and_then(|(pts, _)| pts.last().copied())
                } else {
                    None
                };

                if let Some(anc) = active_anchor {
                    let w_anc = m.transform_point(anc);
                    let guide_len = (self.camera.distance * 1.2).clamp(3.0, 12.0);
                    if let Some(ax) = self.knife_axis_lock {
                        let (adir, (r, g, b)) = match ax {
                            0 => (Vec3::X, (0.98, 0.24, 0.28)),
                            1 => (Vec3::Y, (0.24, 0.92, 0.42)),
                            _ => (Vec3::Z, (0.26, 0.58, 1.0)),
                        };
                        let g0 = m.transform_point(anc - adir * guide_len);
                        let g1 = m.transform_point(anc + adir * guide_len);
                        gizmo.extend_from_slice(&[g0.x, g0.y, g0.z, r, g, b, g1.x, g1.y, g1.z, r, g, b]);
                    } else if self.knife_angle_snap {
                        if let Some(hp) = self.knife_hover_pt {
                            let wh = m.transform_point(hp);
                            let d = wh - w_anc;
                            if d.length() > 1e-4 {
                                let nd = d.normalize();
                                let g0 = w_anc - nd * guide_len;
                                let g1 = w_anc + nd * guide_len;
                                gizmo.extend_from_slice(&[g0.x, g0.y, g0.z, 0.96, 0.97, 1.0, g1.x, g1.y, g1.z, 0.96, 0.97, 1.0]);
                            }
                        }
                    }

                    if let Some(hp) = self.knife_hover_pt {
                        let wh = m.transform_point(hp);
                        let ba = w_anc + (eye - w_anc).normalize() * 0.008;
                        let bb = wh + (eye - wh).normalize() * 0.008;
                        gizmo.extend_from_slice(&[
                            ba.x, ba.y, ba.z, 1.0, 0.36, 0.58,
                            bb.x, bb.y, bb.z, 1.0, 0.36, 0.58,
                        ]);
                    }
                }

                if let Some(hp) = self.knife_hover_pt {
                    let wh = m.transform_point(hp);
                    let (r, g, b) = if self.knife_hover_snapped {
                        (0.18, 0.98, 0.36) // Bright Blender green snap square
                    } else {
                        (0.95, 0.97, 1.0)
                    };
                    draw_square(&mut gizmo, wh, r, g, b, sq * 1.15);
                }
            }
        }
        // 5. 3D Blender-Style Octahedral Bones (depth-free In-Front armature display)
        for obj in &self.scene.objects {
            if !obj.visible || obj.skeleton.bones.is_empty() { continue; }
            let is_active_obj = self.scene.selected_id == Some(obj.id);
            let m = obj.transform.matrix();
            let rots_override = if let (Some(tm), Some(clip)) = (t, &obj.clip) {
                Some(clip.sample(tm, obj.skeleton.bones.len()))
            } else {
                None
            };
            let segs = obj.skeleton.posed_segments(rots_override.as_ref());
            for (bi, &(lh, lt)) in segs.iter().enumerate() {
                let h = m.transform_point(lh);
                let tail = m.transform_point(lt);
                let axis = tail - h;
                let len = axis.length();
                if len < 1e-4 { continue; }
                let dir = axis * (1.0 / len);
                let ref_up = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                let u = dir.cross(ref_up).normalize();
                let v = dir.cross(u).normalize();

                let is_sel_bone = is_active_obj && self.selected_bone == Some(bi);
                let (r, g, b) = if is_sel_bone {
                    (0.22, 0.88, 1.0) // Crisp active cyan
                } else if is_active_obj {
                    (0.92, 0.94, 0.98) // Studio silver-white
                } else {
                    (0.55, 0.60, 0.68) // Muted inactive
                };

                let collar = h + dir * (len * 0.22);
                let rad = (len * 0.11).clamp(0.04, 0.18);
                let c0 = collar + u * rad;
                let c1 = collar + v * rad;
                let c2 = collar - u * rad;
                let c3 = collar - v * rad;
                let ring = [c0, c1, c2, c3];
                for k in 0..4 {
                    let a = ring[k];
                    let b_pt = ring[(k + 1) % 4];
                    // Crisp octahedral wireframe edges
                    gizmo.extend_from_slice(&[h.x, h.y, h.z, r, g, b, a.x, a.y, a.z, r, g, b]);
                    gizmo.extend_from_slice(&[a.x, a.y, a.z, r, g, b, b_pt.x, b_pt.y, b_pt.z, r, g, b]);
                    gizmo.extend_from_slice(&[a.x, a.y, a.z, r, g, b, tail.x, tail.y, tail.z, r, g, b]);
                }
                // Joint diamond highlight at head & tail
                let jr = (rad * 0.55).clamp(0.025, 0.09);
                let (jr_c, jg_c, jb_c) = if is_sel_bone { (1.0, 0.72, 0.20) } else { (r, g, b) };
                for &jp in &[h, tail] {
                    gizmo.extend_from_slice(&[jp.x - jr, jp.y, jp.z, jr_c, jg_c, jb_c, jp.x + jr, jp.y, jp.z, jr_c, jg_c, jb_c]);
                    gizmo.extend_from_slice(&[jp.x, jp.y - jr, jp.z, jr_c, jg_c, jb_c, jp.x, jp.y + jr, jp.z, jr_c, jg_c, jb_c]);
                    gizmo.extend_from_slice(&[jp.x, jp.y, jp.z - jr, jr_c, jg_c, jb_c, jp.x, jp.y, jp.z + jr, jr_c, jg_c, jb_c]);
                }
            }
        }
        self.last_gizmo_buf = gizmo;
        self.scene_generation = self.scene_generation.wrapping_add(1);
    }

    fn project_to_ndc(&self, p: Vec3, aspect: f32) -> Option<(f32, f32, f32)> {
        let (vp, _, _, _, _) = self.effective_view_proj(aspect);
        let x = vp.m[0][0] * p.x + vp.m[1][0] * p.y + vp.m[2][0] * p.z + vp.m[3][0];
        let y = vp.m[0][1] * p.x + vp.m[1][1] * p.y + vp.m[2][1] * p.z + vp.m[3][1];
        let z = vp.m[0][2] * p.x + vp.m[1][2] * p.y + vp.m[2][2] * p.z + vp.m[3][2];
        let w = vp.m[0][3] * p.x + vp.m[1][3] * p.y + vp.m[2][3] * p.z + vp.m[3][3];
        if w <= 1e-4 { return None; }
        Some((x / w, y / w, z / w))
    }

    fn pick_helper_object_ndc(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> Option<u64> {
        let active_cam_id = self.scene.active_camera_object().map(|c| c.id);
        let mut best: Option<(u64, f32)> = None;
        for obj in &self.scene.objects {
            if !obj.visible || obj.is_renderable_mesh() { continue; }
            if self.camera_pov_mode && active_cam_id == Some(obj.id) { continue; }
            let p = self.scene.world_matrix_of(obj.id).transform_point(Vec3::ZERO);
            if let Some((vx, vy, _)) = self.project_to_ndc(p, aspect) {
                let d = ((vx - ndc_x).powi(2) + (vy - ndc_y).powi(2)).sqrt();
                if d < 0.11 && best.map(|b| d < b.1).unwrap_or(true) {
                    best = Some((obj.id, d));
                }
            }
        }
        best.map(|b| b.0)
    }

    fn gizmo_len(&self) -> f32 {
        (self.camera.distance * 0.25).clamp(0.65, 3.0)
    }

    fn append_bone_solids(&self, solid: &mut Vec<f32>, anim_t: Option<f32>) {
        for obj in &self.scene.objects {
            if !obj.visible || obj.skeleton.bones.is_empty() { continue; }
            let is_active_obj = self.scene.selected_id == Some(obj.id);
            let m = obj.transform.matrix();
            let rots_override = if let (Some(tm), Some(clip)) = (anim_t, &obj.clip) {
                Some(clip.sample(tm, obj.skeleton.bones.len()))
            } else {
                None
            };
            let segs = obj.skeleton.posed_segments(rots_override.as_ref());
            for (bi, &(lh, lt)) in segs.iter().enumerate() {
                let h = m.transform_point(lh);
                let tail = m.transform_point(lt);
                let axis = tail - h;
                let len = axis.length();
                if len < 1e-4 { continue; }
                let dir = axis * (1.0 / len);
                let ref_up = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                let u = dir.cross(ref_up).normalize();
                let v = dir.cross(u).normalize();

                let is_sel_bone = is_active_obj && self.selected_bone == Some(bi);
                let rgba: [f32; 4] = if is_sel_bone {
                    [0.24, 0.88, 1.0, 0.68]
                } else if is_active_obj {
                    [0.86, 0.89, 0.94, 0.46]
                } else {
                    [0.52, 0.56, 0.64, 0.34]
                };
                let joint_rgba = if is_sel_bone {
                    [1.0, 0.72, 0.22, 0.88]
                } else {
                    [rgba[0], rgba[1], rgba[2], (rgba[3] + 0.16).min(0.85)]
                };

                let collar = h + dir * (len * 0.22);
                let rad = (len * 0.11).clamp(0.04, 0.18);
                let ring = [
                    collar + u * rad,
                    collar + v * rad,
                    collar - u * rad,
                    collar - v * rad,
                ];
                for k in 0..4 {
                    let a = ring[k];
                    let b_pt = ring[(k + 1) % 4];
                    let n1 = (a - h).cross(b_pt - h);
                    let n1 = if n1.length() > 1e-6 { n1.normalize() } else { dir };
                    push_gizmo_tri(solid, h, a, b_pt, n1, rgba);
                    let n2 = (b_pt - tail).cross(a - tail);
                    let n2 = if n2.length() > 1e-6 { n2.normalize() } else { dir };
                    push_gizmo_tri(solid, a, tail, b_pt, n2, rgba);
                }
                let jr = (rad * 0.55).clamp(0.025, 0.085);
                push_gizmo_sphere(solid, h, jr, joint_rgba);
                push_gizmo_sphere(solid, tail, jr * 0.82, joint_rgba);
            }
        }
    }

    fn rebuild_gizmo_solid_buf(&mut self, anim_t: Option<f32>) {
        let mut solid: Vec<f32> = Vec::new();
        self.last_gizmo_cam_dist = self.camera.distance;
        self.append_bone_solids(&mut solid, anim_t);
        if !matches!(self.active_tool.as_str(), "move" | "rotate" | "scale" | "gizmo") {
            self.last_gizmo_solid_buf = solid;
            return;
        }
        let Some(c) = self.gizmo_origin(anim_t) else {
            self.last_gizmo_solid_buf = solid;
            return;
        };

        self.last_gizmo_cam_yaw = self.camera.yaw_deg;
        self.last_gizmo_cam_pitch = self.camera.pitch_deg;
        let len = self.gizmo_len();
        let lock = self.gizmo_axis_lock;
        let gold: [f32; 4] = [1.0, 0.90, 0.22, 0.94];
        let col_for = |handle: GizmoHandle, base: [f32; 4]| -> [f32; 4] {
            if lock == Some(handle) {
                [gold[0], gold[1], gold[2], (base[3] + 0.26).min(0.95)]
            } else if lock.is_some() {
                [base[0] * 0.68, base[1] * 0.68, base[2] * 0.68, base[3] * 0.62]
            } else {
                base
            }
        };

        let red = [0.96, 0.28, 0.32, 0.72];
        let green = [0.26, 0.90, 0.46, 0.72];
        let blue = [0.28, 0.60, 0.98, 0.72];
        let white = [0.93, 0.95, 0.98, 0.74];

        let eye = self.camera.eye();
        let cam_fwd = (self.camera.target - eye).normalize();

        match self.active_tool.as_str() {
            "move" => {
                // Center free-move sphere
                push_gizmo_sphere(&mut solid, c, len * 0.088, col_for(GizmoHandle::MoveFree, white));
                // 3 Planar Move Handles (XY=blue, XZ=green, YZ=red)
                let p0 = len * 0.24;
                let p1 = len * 0.48;
                push_gizmo_plane_quad(&mut solid, c, Vec3::X, Vec3::Y, p0, p1, col_for(GizmoHandle::MoveXY, [0.26, 0.58, 0.98, 0.38]));
                push_gizmo_plane_quad(&mut solid, c, Vec3::X, Vec3::Z, p0, p1, col_for(GizmoHandle::MoveXZ, [0.24, 0.90, 0.44, 0.38]));
                push_gizmo_plane_quad(&mut solid, c, Vec3::Y, Vec3::Z, p0, p1, col_for(GizmoHandle::MoveYZ, [0.96, 0.26, 0.30, 0.38]));
                // Thick cylindrical shafts + solid 3D Cone tips
                for (dir, base_col, h) in [
                    (Vec3::X, red, GizmoHandle::MoveX),
                    (Vec3::Y, green, GizmoHandle::MoveY),
                    (Vec3::Z, blue, GizmoHandle::MoveZ),
                ] {
                    let col = col_for(h, base_col);
                    push_gizmo_cylinder(&mut solid, c + dir * (len * 0.09), c + dir * (len * 0.80), len * 0.036, 12, col);
                    push_gizmo_cone(&mut solid, c + dir * (len * 0.77), c + dir * (len * 1.12), len * 0.112, 16, col);
                }
            }
            "rotate" => {
                push_gizmo_sphere(&mut solid, c, len * 0.075, col_for(GizmoHandle::RotateView, white));
                for (axis, base_col, h) in [
                    (Vec3::X, red, GizmoHandle::RotateX),
                    (Vec3::Y, green, GizmoHandle::RotateY),
                    (Vec3::Z, blue, GizmoHandle::RotateZ),
                ] {
                    let col = col_for(h, base_col);
                    push_gizmo_torus(&mut solid, c, axis, len * 0.88, len * 0.030, 36, 8, col);
                }
                // Outer camera-facing trackball ring
                push_gizmo_torus(
                    &mut solid,
                    c,
                    cam_fwd,
                    len * 1.04,
                    len * 0.018,
                    40,
                    8,
                    col_for(GizmoHandle::RotateView, [0.88, 0.90, 0.96, 0.60]),
                );
            }
            "scale" => {
                push_gizmo_box(&mut solid, c, len * 0.095, col_for(GizmoHandle::ScaleUniform, white));
                let p0 = len * 0.24;
                let p1 = len * 0.45;
                push_gizmo_plane_quad(&mut solid, c, Vec3::X, Vec3::Y, p0, p1, col_for(GizmoHandle::ScaleXY, [0.26, 0.58, 0.98, 0.38]));
                push_gizmo_plane_quad(&mut solid, c, Vec3::X, Vec3::Z, p0, p1, col_for(GizmoHandle::ScaleXZ, [0.24, 0.90, 0.44, 0.38]));
                push_gizmo_plane_quad(&mut solid, c, Vec3::Y, Vec3::Z, p0, p1, col_for(GizmoHandle::ScaleYZ, [0.96, 0.26, 0.30, 0.38]));
                for (dir, base_col, h) in [
                    (Vec3::X, red, GizmoHandle::ScaleX),
                    (Vec3::Y, green, GizmoHandle::ScaleY),
                    (Vec3::Z, blue, GizmoHandle::ScaleZ),
                ] {
                    let col = col_for(h, base_col);
                    push_gizmo_cylinder(&mut solid, c + dir * (len * 0.10), c + dir * (len * 0.88), len * 0.034, 12, col);
                    push_gizmo_box(&mut solid, c + dir * (len * 0.94), len * 0.092, col);
                }
            }
            "gizmo" => {
                // Unified Blender/Unity-style All-in-One Transform Gizmo (Move Cones + Rotate Rings + Scale Cubes + Planar Squares)
                push_gizmo_sphere(&mut solid, c, len * 0.082, col_for(GizmoHandle::MoveFree, white));
                let p0 = len * 0.20;
                let p1 = len * 0.37;
                push_gizmo_plane_quad(&mut solid, c, Vec3::X, Vec3::Y, p0, p1, col_for(GizmoHandle::MoveXY, [0.26, 0.58, 0.98, 0.36]));
                push_gizmo_plane_quad(&mut solid, c, Vec3::X, Vec3::Z, p0, p1, col_for(GizmoHandle::MoveXZ, [0.24, 0.90, 0.44, 0.36]));
                push_gizmo_plane_quad(&mut solid, c, Vec3::Y, Vec3::Z, p0, p1, col_for(GizmoHandle::MoveYZ, [0.96, 0.26, 0.30, 0.36]));
                // Rotate rings at 0.72 * len
                for (axis, base_col, rh) in [
                    (Vec3::X, red, GizmoHandle::RotateX),
                    (Vec3::Y, green, GizmoHandle::RotateY),
                    (Vec3::Z, blue, GizmoHandle::RotateZ),
                ] {
                    push_gizmo_torus(&mut solid, c, axis, len * 0.72, len * 0.022, 36, 8, col_for(rh, base_col));
                }
                // Move shafts + Scale cubes at 0.52 * len + Move Cones at 0.84..1.16 * len
                for (dir, base_col, mh, sh) in [
                    (Vec3::X, red, GizmoHandle::MoveX, GizmoHandle::ScaleX),
                    (Vec3::Y, green, GizmoHandle::MoveY, GizmoHandle::ScaleY),
                    (Vec3::Z, blue, GizmoHandle::MoveZ, GizmoHandle::ScaleZ),
                ] {
                    let mcol = col_for(mh, base_col);
                    let scol = col_for(sh, base_col);
                    push_gizmo_cylinder(&mut solid, c + dir * (len * 0.09), c + dir * (len * 0.86), len * 0.032, 12, mcol);
                    push_gizmo_box(&mut solid, c + dir * (len * 0.52), len * 0.068, scol);
                    push_gizmo_cone(&mut solid, c + dir * (len * 0.83), c + dir * (len * 1.16), len * 0.106, 16, mcol);
                }
            }
            _ => {}
        }

        self.last_gizmo_solid_buf = solid;
        self.gizmo_generation = self.gizmo_generation.wrapping_add(1);
    }

    fn hit_test_ring_ndc(&self, c: Vec3, axis: Vec3, radius: f32, ndc_x: f32, ndc_y: f32, aspect: f32) -> Option<f32> {
        let ref_v = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = axis.cross(ref_v).normalize();
        let v = axis.cross(u).normalize();
        let segs = 36usize;
        let mut best: Option<f32> = None;
        let mut prev = self.project_to_ndc(c + u * radius, aspect);
        for i in 1..=segs {
            let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let pt = c + (u * ang.cos() + v * ang.sin()) * radius;
            let cur = self.project_to_ndc(pt, aspect);
            if let (Some((ax, ay, _)), Some((bx, by, _))) = (prev, cur) {
                let d = point_to_segment_dist_2d(ndc_x, ndc_y, ax, ay, bx, by);
                if best.map(|b| d < b).unwrap_or(true) {
                    best = Some(d);
                }
            }
            prev = cur;
        }
        best
    }

    fn hit_test_gizmo_handle(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> Option<GizmoHandle> {
        let c = self.gizmo_origin(None)?;
        let len = self.gizmo_len();
        let (cx, cy, _) = self.project_to_ndc(c, aspect)?;

        let mut best: Option<(GizmoHandle, f32)> = None;
        let mut consider = |h: GizmoHandle, d: f32, thresh: f32| {
            if d < thresh && best.map(|b| d < b.1).unwrap_or(true) {
                best = Some((h, d));
            }
        };

        let center_dist = ((ndc_x - cx).powi(2) + (ndc_y - cy).powi(2)).sqrt();

        match self.active_tool.as_str() {
            "move" => {
                consider(GizmoHandle::MoveFree, center_dist, 0.072);
                // Planar handles
                let pmid = len * 0.36;
                for (u, v, h) in [
                    (Vec3::X, Vec3::Y, GizmoHandle::MoveXY),
                    (Vec3::X, Vec3::Z, GizmoHandle::MoveXZ),
                    (Vec3::Y, Vec3::Z, GizmoHandle::MoveYZ),
                ] {
                    if let Some((px, py, _)) = self.project_to_ndc(c + (u + v) * pmid, aspect) {
                        let d = ((ndc_x - px).powi(2) + (ndc_y - py).powi(2)).sqrt();
                        consider(h, d, 0.072);
                    }
                }
                // Axis shafts + cones
                for (dir, h) in [
                    (Vec3::X, GizmoHandle::MoveX),
                    (Vec3::Y, GizmoHandle::MoveY),
                    (Vec3::Z, GizmoHandle::MoveZ),
                ] {
                    if let Some((ex, ey, _)) = self.project_to_ndc(c + dir * (len * 1.12), aspect) {
                        let d = point_to_segment_dist_2d(ndc_x, ndc_y, cx, cy, ex, ey);
                        consider(h, d, 0.095);
                    }
                }
            }
            "rotate" => {
                for (axis, h) in [
                    (Vec3::X, GizmoHandle::RotateX),
                    (Vec3::Y, GizmoHandle::RotateY),
                    (Vec3::Z, GizmoHandle::RotateZ),
                ] {
                    if let Some(d) = self.hit_test_ring_ndc(c, axis, len * 0.88, ndc_x, ndc_y, aspect) {
                        consider(h, d, 0.080);
                    }
                }
                let eye = self.camera.eye();
                let cam_fwd = (self.camera.target - eye).normalize();
                if let Some(d) = self.hit_test_ring_ndc(c, cam_fwd, len * 1.04, ndc_x, ndc_y, aspect) {
                    consider(GizmoHandle::RotateView, d, 0.075);
                }
                consider(GizmoHandle::RotateView, center_dist, 0.068);
            }
            "scale" => {
                consider(GizmoHandle::ScaleUniform, center_dist, 0.078);
                let pmid = len * 0.345;
                for (u, v, h) in [
                    (Vec3::X, Vec3::Y, GizmoHandle::ScaleXY),
                    (Vec3::X, Vec3::Z, GizmoHandle::ScaleXZ),
                    (Vec3::Y, Vec3::Z, GizmoHandle::ScaleYZ),
                ] {
                    if let Some((px, py, _)) = self.project_to_ndc(c + (u + v) * pmid, aspect) {
                        let d = ((ndc_x - px).powi(2) + (ndc_y - py).powi(2)).sqrt();
                        consider(h, d, 0.070);
                    }
                }
                for (dir, h) in [
                    (Vec3::X, GizmoHandle::ScaleX),
                    (Vec3::Y, GizmoHandle::ScaleY),
                    (Vec3::Z, GizmoHandle::ScaleZ),
                ] {
                    if let Some((ex, ey, _)) = self.project_to_ndc(c + dir * (len * 1.02), aspect) {
                        let d = point_to_segment_dist_2d(ndc_x, ndc_y, cx, cy, ex, ey);
                        consider(h, d, 0.095);
                    }
                }
            }
            "gizmo" => {
                consider(GizmoHandle::MoveFree, center_dist, 0.068);
                // Priority 1: Scale cubes at 0.52 * len (give slight priority bias when tapped directly)
                for (dir, sh) in [
                    (Vec3::X, GizmoHandle::ScaleX),
                    (Vec3::Y, GizmoHandle::ScaleY),
                    (Vec3::Z, GizmoHandle::ScaleZ),
                ] {
                    if let Some((sx, sy, _)) = self.project_to_ndc(c + dir * (len * 0.52), aspect) {
                        let d = ((ndc_x - sx).powi(2) + (ndc_y - sy).powi(2)).sqrt();
                        consider(sh, d * 0.85, 0.062);
                    }
                }
                // Priority 2: Move cone tips + outer shaft (0.68..1.16 * len)
                for (dir, mh) in [
                    (Vec3::X, GizmoHandle::MoveX),
                    (Vec3::Y, GizmoHandle::MoveY),
                    (Vec3::Z, GizmoHandle::MoveZ),
                ] {
                    if let (Some((s0x, s0y, _)), Some((s1x, s1y, _))) = (
                        self.project_to_ndc(c + dir * (len * 0.66), aspect),
                        self.project_to_ndc(c + dir * (len * 1.16), aspect),
                    ) {
                        let d = point_to_segment_dist_2d(ndc_x, ndc_y, s0x, s0y, s1x, s1y);
                        consider(mh, d * 0.90, 0.095);
                    }
                }
                // Priority 3: Rotate torus rings at 0.72 * len
                for (axis, rh) in [
                    (Vec3::X, GizmoHandle::RotateX),
                    (Vec3::Y, GizmoHandle::RotateY),
                    (Vec3::Z, GizmoHandle::RotateZ),
                ] {
                    if let Some(d) = self.hit_test_ring_ndc(c, axis, len * 0.72, ndc_x, ndc_y, aspect) {
                        consider(rh, d, 0.072);
                    }
                }
                // Priority 4: Planar move squares
                let pmid = len * 0.285;
                for (u, v, ph) in [
                    (Vec3::X, Vec3::Y, GizmoHandle::MoveXY),
                    (Vec3::X, Vec3::Z, GizmoHandle::MoveXZ),
                    (Vec3::Y, Vec3::Z, GizmoHandle::MoveYZ),
                ] {
                    if let Some((px, py, _)) = self.project_to_ndc(c + (u + v) * pmid, aspect) {
                        let d = ((ndc_x - px).powi(2) + (ndc_y - py).powi(2)).sqrt();
                        consider(ph, d, 0.064);
                    }
                }
                // Fallback: inner move shafts
                for (dir, mh) in [
                    (Vec3::X, GizmoHandle::MoveX),
                    (Vec3::Y, GizmoHandle::MoveY),
                    (Vec3::Z, GizmoHandle::MoveZ),
                ] {
                    if let Some((ex, ey, _)) = self.project_to_ndc(c + dir * (len * 1.16), aspect) {
                        let d = point_to_segment_dist_2d(ndc_x, ndc_y, cx, cy, ex, ey);
                        consider(mh, d, 0.080);
                    }
                }
            }
            _ => {}
        }

        best.map(|b| b.0)
    }

    fn screen_ray(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> (Vec3, Vec3) {
        let (_, eye, fwd, up, fov_deg) = self.effective_view_proj(aspect);
        let right = fwd.cross(up).normalize();
        let half_h = (fov_deg.to_radians() * 0.5).tan();
        let half_w = half_h * aspect.max(0.1);
        let dir = (fwd + right * (ndc_x * half_w) + up * (ndc_y * half_h)).normalize();
        (eye, dir)
    }

    fn raycast_scene_face(&self, origin: Vec3, dir: Vec3) -> Option<(u64, usize, Vec3, f32)> {
        let mut best: Option<(u64, usize, Vec3, f32)> = None;
        for obj in &self.scene.objects {
            if !self.scene.is_effectively_visible(obj.id) { continue; }
            let wm = self.scene.object_world_mesh(obj, None);
            for (fi, face) in wm.faces.iter().enumerate() {
                if face.len() < 3 { continue; }
                for k in 1..(face.len() - 1) {
                    let i0 = face[0];
                    let i1 = face[k];
                    let i2 = face[k + 1];
                    if let Some(t) = ray_triangle(origin, dir, wm.vertices[i0], wm.vertices[i1], wm.vertices[i2]) {
                        if best.map(|b| t < b.3).unwrap_or(true) {
                            best = Some((obj.id, fi, origin + dir * t, t));
                        }
                    }
                }
            }
        }
        best
    }

    fn pick_closest_vertex_ndc(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> Option<usize> {
        let obj = self.scene.selected()?;
        if !obj.visible { return None; }
        let wm = self.scene.object_world_mesh(obj, None);
        let mut best: Option<(usize, f32)> = None;
        for (vi, &v) in wm.vertices.iter().enumerate() {
            if let Some((vx, vy, _)) = self.project_to_ndc(v, aspect) {
                let d = ((vx - ndc_x).powi(2) + (vy - ndc_y).powi(2)).sqrt();
                if d < 0.14 && best.map(|b| d < b.1).unwrap_or(true) {
                    best = Some((vi, d));
                }
            }
        }
        best.map(|b| b.0)
    }

    fn pick_closest_edge_ndc(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> Option<(usize, usize)> {
        let obj = self.scene.selected()?;
        if !obj.visible { return None; }
        let wm = self.scene.object_world_mesh(obj, None);
        let mut best: Option<((usize, usize), f32)> = None;
        for (a, b) in wm.unique_edges() {
            if let (Some((ax, ay, _)), Some((bx, by, _))) = (
                self.project_to_ndc(wm.vertices[a], aspect),
                self.project_to_ndc(wm.vertices[b], aspect),
            ) {
                let d = point_to_segment_dist_2d(ndc_x, ndc_y, ax, ay, bx, by);
                if d < 0.10 && best.map(|prev| d < prev.1).unwrap_or(true) {
                    best = Some(((a, b), d));
                }
            }
        }
        best.map(|b| b.0)
    }

    fn active_edit_faces(&self) -> Vec<usize> {
        if !self.selected_faces.is_empty() {
            let mut v: Vec<usize> = self.selected_faces.iter().copied().collect();
            v.sort_unstable();
            return v;
        }
        if let Some(obj) = self.scene.selected() {
            return (0..obj.mesh.faces.len()).collect();
        }
        Vec::new()
    }
}

fn point_to_segment_dist_2d(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len2 = abx * abx + aby * aby;
    if len2 < 1e-8 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0);
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

fn ray_triangle(orig: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let eps = 1e-6;
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < eps { return None; }
    let f = 1.0 / a;
    let s = orig - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) { return None; }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 { return None; }
    let t = f * e2.dot(q);
    if t > eps { Some(t) } else { None }
}

// ========================== C-ABI EXPORTS ==========================

#[no_mangle]
pub extern "C" fn forgemesh_init() -> i32 {
    state().lock().unwrap().scene.objects.len() as i32
}

#[no_mangle]
pub extern "C" fn forgemesh_orbit(dx_deg: f32, dy_deg: f32, zoom_delta: f32) {
    let mut app = state().lock().unwrap();
    if app.camera_pov_mode {
        app.camera_pov_mode = false;
        app.rebuild_buffers();
    }
    app.camera.yaw_deg = (app.camera.yaw_deg + dx_deg) % 360.0;
    app.camera.pitch_deg = (app.camera.pitch_deg + dy_deg).clamp(-85.0, 85.0);
    app.camera.distance = (app.camera.distance + zoom_delta).clamp(1.1, 45.0);
}

#[no_mangle]
pub extern "C" fn forgemesh_pan(dx: f32, dy: f32) {
    let mut app = state().lock().unwrap();
    if app.camera_pov_mode {
        app.camera_pov_mode = false;
        app.rebuild_buffers();
    }
    let eye = app.camera.eye();
    let fwd = (app.camera.target - eye).normalize();
    let right = fwd.cross(Vec3::Y).normalize();
    let up = right.cross(fwd).normalize();
    let scale = app.camera.distance * 0.0022;
    app.camera.target += right * (-dx * scale) + up * (dy * scale);
}

#[no_mangle]
pub extern "C" fn forgemesh_tick(dt_sec: f32) -> i32 {
    let mut app = state().lock().unwrap();
    let dt = dt_sec.clamp(0.0, 0.05);
    let mut dirty = false;

    if app.physics_live {
        if forgemesh_core::physics::step_scene_physics(&mut app.scene, dt) {
            dirty = true;
        } else {
            app.physics_live = false;
        }
    }
    if app.scene.vfx.playing {
        if app.scene.vfx.step(dt) {
            dirty = true;
        }
    }

    if app.anim_playing {
        let fps = app.scene.timeline.fps.max(1.0);
        let start = app.scene.timeline.start_frame as f32;
        let end = app.scene.timeline.end_frame as f32;
        let mut next_frame = app.scene.timeline.current_frame + dt * fps;
        if next_frame > end {
            if app.scene.timeline.loop_playback {
                next_frame = start + (next_frame - end);
            } else {
                next_frame = end;
                app.anim_playing = false;
            }
        }
        app.evaluate_timeline_frame(next_frame);
        dirty = true;
    }

    if !dirty {
        return 0;
    }
    app.rebuild_buffers();
    1
}

#[no_mangle]
pub extern "C" fn forgemesh_set_frame(frame: f32) -> i32 {
    let mut app = state().lock().unwrap();
    app.evaluate_timeline_frame(frame);
    app.rebuild_buffers();
    app.scene.timeline.current_frame.round() as i32
}

#[no_mangle]
pub extern "C" fn forgemesh_timeline_json() -> *mut c_char {
    let app = state().lock().unwrap();
    let tl = &app.scene.timeline;
    let selected_name = app
        .scene
        .selected()
        .map(|o| o.name.replace('\\', "\\\\").replace('"', "\\\""))
        .unwrap_or_default();
    let obj_keys: Vec<String> = app
        .scene
        .selected()
        .map(|o| o.anim_track.keyframe_frames().into_iter().map(|f| f.to_string()).collect())
        .unwrap_or_default();
    let fcurves: Vec<String> = app
        .scene
        .selected()
        .map(|o| {
            o.anim_track
                .keyframes
                .iter()
                .map(|k| {
                    format!(
                        r#"{{"f":{},"p":[{:.4},{:.4},{:.4}],"r":[{:.2},{:.2},{:.2}],"s":[{:.4},{:.4},{:.4}],"e":"{}","c":[{:.3},{:.3},{:.3},{:.3}]}}"#,
                        k.frame,
                        k.position.x, k.position.y, k.position.z,
                        k.rotation_deg.x, k.rotation_deg.y, k.rotation_deg.z,
                        k.scale.x, k.scale.y, k.scale.z,
                        k.easing.as_str(),
                        k.curve[0], k.curve[1], k.curve[2], k.curve[3],
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let cam_keys: Vec<String> = tl.camera_track.keyframe_frames().into_iter().map(|f| f.to_string()).collect();
    let total_tracks = app.scene.objects.iter().filter(|o| !o.anim_track.keyframes.is_empty()).count();
    let json = format!(
        r#"{{"frame":{:.1},"start":{},"end":{},"fps":{:.0},"playing":{},"auto_key":{},"onion_skin":{},"cam_track":{},"easing":"{}","animated_objects":{},"selected_name":"{}","obj_keys":[{}],"cam_keys":[{}],"fcurves":[{}]}}"#,
        tl.current_frame,
        tl.start_frame,
        tl.end_frame,
        tl.fps,
        app.anim_playing,
        tl.auto_key,
        tl.onion_skin,
        tl.cam_track_enabled,
        tl.default_easing.as_str(),
        total_tracks,
        selected_name,
        obj_keys.join(","),
        cam_keys.join(","),
        fcurves.join(","),
    );
    CString::new(json).unwrap().into_raw()
}

#[no_mangle]
pub extern "C" fn forgemesh_viewport_touch(
    phase: i32, ndc_x: f32, ndc_y: f32, dx_px: f32, dy_px: f32, aspect: f32,
) -> i32 {
    let mut app = state().lock().unwrap();
    let (orig, dir) = app.screen_ray(ndc_x, ndc_y, aspect);
    let mode = app.workspace_mode.clone();
    let tool = app.active_tool.clone();

    // 0. Blender-Parity Mobile 3D Knife Tool (slide-to-aim & release to place cut vertices, chained cuts, Mid/X/Y/Z/30° snap)
    if tool == "knife" {
        if let Some(obj) = app.scene.selected() {
            let sel_id = obj.id;
            let m = obj.transform.matrix();
            let mesh_clone = obj.mesh.clone();
            let wm = app.scene.object_world_mesh(obj, None);
            let bb = wm.bounds();
            let (bmin, bmax) = (bb.min, bb.max);
            let center = (bmin + bmax) * 0.5;
            let radius = ((bmax - bmin).length() * 0.5).max(0.5);
            let eye = app.camera.eye();
            let cam_fwd = (app.camera.target - eye).normalize();
            let cam_right = cam_fwd.cross(Vec3::Y).normalize();
            let cam_up = cam_right.cross(cam_fwd).normalize();
            let cam_right_l = AppState::world_to_local_dir(&m, cam_right);
            let cam_up_l = AppState::world_to_local_dir(&m, cam_up);
            let ldir = AppState::world_to_local_dir(&m, cam_fwd);

            let ray_hit = app.raycast_scene_face(orig, dir).and_then(|(hid, fi, hpt, _)| {
                if hid == sel_id { Some((Some(fi), hpt, true)) } else { None }
            });
            let hit_info = match ray_hit {
                Some(h) => Some(h),
                None => {
                    let denom = dir.dot(cam_fwd);
                    if denom.abs() > 1e-5 {
                        let t_plane = (center - orig).dot(cam_fwd) / denom;
                        if t_plane > 0.0 {
                            let pt = orig + dir * t_plane;
                            let near = (pt - center).length() <= radius * 1.45;
                            Some((None, pt, near))
                        } else { None }
                    } else { None }
                }
            };

            let prev_anchor = if app.knife_chain_open {
                app.knife_strokes.last().and_then(|(pts, _)| pts.last().copied())
            } else {
                None
            };
            let chain_start = if app.knife_chain_open {
                app.knife_strokes.last().and_then(|(pts, _)| if pts.len() >= 3 { pts.first().copied() } else { None })
            } else {
                None
            };

            if phase == 0 {
                if let Some((fi_opt, wpt, near_mesh)) = hit_info {
                    if near_mesh {
                        let raw_l = AppState::world_to_local_point(&m, wpt);
                        let (snapped_pt, h_edge, is_snap) = AppState::snap_knife_point(
                            &mesh_clone, fi_opt, raw_l, prev_anchor, chain_start,
                            app.knife_mid_snap, app.knife_axis_lock, app.knife_angle_snap,
                            cam_right_l, cam_up_l,
                        );
                        if !app.knife_chain_open || app.knife_strokes.is_empty() {
                            app.knife_strokes.push((vec![snapped_pt], ldir));
                            app.knife_chain_open = true;
                        }
                        app.knife_hover_pt = Some(snapped_pt);
                        app.knife_hover_edge = h_edge;
                        app.knife_hover_snapped = is_snap;
                        app.rebuild_buffers();
                        return 1;
                    }
                }
                return 0;
            }
            if phase == 1 {
                if let Some((fi_opt, wpt, _)) = hit_info {
                    let raw_l = AppState::world_to_local_point(&m, wpt);
                    let (snapped_pt, h_edge, is_snap) = AppState::snap_knife_point(
                        &mesh_clone, fi_opt, raw_l, prev_anchor, chain_start,
                        app.knife_mid_snap, app.knife_axis_lock, app.knife_angle_snap,
                        cam_right_l, cam_up_l,
                    );
                    app.knife_hover_pt = Some(snapped_pt);
                    app.knife_hover_edge = h_edge;
                    app.knife_hover_snapped = is_snap;
                    app.rebuild_buffers();
                }
                return 1;
            }
            if phase == 2 {
                if let Some(hp) = app.knife_hover_pt.take() {
                    if let Some((pts, _)) = app.knife_strokes.last_mut() {
                        let far_enough = pts.last().map(|p| (*p - hp).length() > 0.025).unwrap_or(true);
                        if far_enough {
                            pts.push(hp);
                        }
                    }
                }
                app.knife_hover_edge = None;
                app.knife_hover_snapped = false;
                app.rebuild_buffers();
                return 1;
            }
        }
        return 0;
    }

    // 0b. Clean Tap Release (phase == 3): Select object/helper or tap empty viewport space to UNSELECT
    if phase == 3 {
        if mode == "object" || mode == "animate" {
            if let Some(hid) = app.pick_helper_object_ndc(ndc_x, ndc_y, aspect) {
                app.scene.select_single(hid);
                app.clear_sub_selection();
                app.gizmo_axis_lock = None;
                app.rebuild_buffers();
                return 1;
            }
            if let Some((hit_id, _, _, _)) = app.raycast_scene_face(orig, dir) {
                app.scene.select_single(hit_id);
                app.clear_sub_selection();
                app.gizmo_axis_lock = None;
                app.rebuild_buffers();
                return 1;
            }
            if app.scene.selected_id.is_some() || !app.scene.selected_ids.is_empty() {
                app.scene.clear_selection();
                app.clear_sub_selection();
                app.gizmo_axis_lock = None;
                app.rebuild_buffers();
                return 1;
            }
            return 0;
        }
        if mode == "edit" {
            let hit_any = match app.sub_select_mode.as_str() {
                "vert" => app.pick_closest_vertex_ndc(ndc_x, ndc_y, aspect).is_some(),
                "edge" => app.pick_closest_edge_ndc(ndc_x, ndc_y, aspect).is_some(),
                _ => app.raycast_scene_face(orig, dir).is_some(),
            };
            if !hit_any && (!app.selected_verts.is_empty() || !app.selected_faces.is_empty()) {
                app.clear_sub_selection();
                app.gizmo_axis_lock = None;
                app.rebuild_buffers();
                return 1;
            }
            return 0;
        }
        if mode == "rig" {
            if tool != "bone_place" && app.selected_bone.is_some() {
                app.selected_bone = None;
                app.gizmo_axis_lock = None;
                app.rebuild_buffers();
                return 1;
            }
            return 0;
        }
        return 0;
    }

    // 1. Axis-Constrained, Planar, Ring & Unified Transform Tools (Gizmo / Move / Rotate / Scale)
    if matches!(tool.as_str(), "move" | "rotate" | "scale" | "gizmo") {
        if phase == 0 {
            app.last_touch_ndc = Some((ndc_x, ndc_y));
            if let Some(handle) = app.hit_test_gizmo_handle(ndc_x, ndc_y, aspect) {
                app.gizmo_axis_lock = Some(handle);
                app.scene.push_undo(format!("Transform {} handle", tool));
                app.rebuild_buffers();
                return 1;
            }
            let helper_hit = app.pick_helper_object_ndc(ndc_x, ndc_y, aspect);
            if helper_hit.is_some() && app.scene.selected_id == helper_hit {
                app.gizmo_axis_lock = Some(match tool.as_str() {
                    "rotate" => GizmoHandle::RotateView,
                    "scale" => GizmoHandle::ScaleUniform,
                    _ => GizmoHandle::MoveFree,
                });
                app.scene.push_undo(format!("Transform {}", tool));
                app.rebuild_buffers();
                return 1;
            }
            if let Some((hit_id, _, _, _)) = app.raycast_scene_face(orig, dir) {
                if app.scene.selected_id == Some(hit_id) {
                    app.gizmo_axis_lock = Some(match tool.as_str() {
                        "rotate" => GizmoHandle::RotateView,
                        "scale" => GizmoHandle::ScaleUniform,
                        _ => GizmoHandle::MoveFree,
                    });
                    app.scene.push_undo(format!("Transform {}", tool));
                    app.rebuild_buffers();
                    return 1;
                }
            }
            return 0;
        }
        if phase == 1 {
            let prev_ndc = app.last_touch_ndc.unwrap_or((ndc_x, ndc_y));
            app.last_touch_ndc = Some((ndc_x, ndc_y));
            let d_ndc_x = ndc_x - prev_ndc.0;
            let d_ndc_y = ndc_y - prev_ndc.1;

            let eye = app.camera.eye();
            let fwd = (app.camera.target - eye).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd).normalize();
            let dist_scale = (app.camera.distance * 0.00125).clamp(0.0022, 0.018);
            let world_drag = right * (dx_px * dist_scale) + up * (-dy_px * dist_scale);
            let origin_c = app.gizmo_origin(None).unwrap_or(Vec3::ZERO);
            let handle = app.gizmo_axis_lock.unwrap_or(match tool.as_str() {
                "rotate" => GizmoHandle::RotateView,
                "scale" => GizmoHandle::ScaleUniform,
                _ => GizmoHandle::MoveFree,
            });

            // Helper: 1:1 screen-space projected axis scalar
            let axis_drag_amount = |axis: Vec3| -> f32 {
                if let (Some((cx, cy, _)), Some((ex, ey, _))) = (
                    app.project_to_ndc(origin_c, aspect),
                    app.project_to_ndc(origin_c + axis * app.gizmo_len(), aspect),
                ) {
                    let sx = ex - cx;
                    let sy = ey - cy;
                    let slen2 = sx * sx + sy * sy;
                    if slen2 > 1e-5 {
                        let proj = (d_ndc_x * sx + d_ndc_y * sy) / slen2;
                        return (proj * app.gizmo_len()).clamp(-2.5, 2.5);
                    }
                }
                world_drag.dot(axis)
            };

            // Helper: ray-plane intersection delta for 2-axis planar handles & free move
            let plane_drag_delta = |normal: Vec3| -> Vec3 {
                let (o0, d0) = app.screen_ray(prev_ndc.0, prev_ndc.1, aspect);
                let (o1, d1) = app.screen_ray(ndc_x, ndc_y, aspect);
                let den0 = d0.dot(normal);
                let den1 = d1.dot(normal);
                if den0.abs() > 0.08 && den1.abs() > 0.08 {
                    let t0 = (origin_c - o0).dot(normal) / den0;
                    let t1 = (origin_c - o1).dot(normal) / den1;
                    if t0 > 0.05 && t1 > 0.05 && t0 < 200.0 && t1 < 200.0 {
                        let delta = (o1 + d1 * t1) - (o0 + d0 * t0);
                        let m = delta.length();
                        if m < 2.5 {
                            return delta;
                        }
                    }
                }
                world_drag - normal * world_drag.dot(normal)
            };

            // Helper: angular delta around projected gizmo center for Rotate rings
            let ring_angle_deg = |axis: Vec3| -> f32 {
                if let Some((cx, cy, _)) = app.project_to_ndc(origin_c, aspect) {
                    let a0 = (prev_ndc.1 - cy).atan2((prev_ndc.0 - cx) * aspect);
                    let a1 = (ndc_y - cy).atan2((ndc_x - cx) * aspect);
                    let mut da = a1 - a0;
                    if da > std::f32::consts::PI { da -= std::f32::consts::TAU; }
                    if da < -std::f32::consts::PI { da += std::f32::consts::TAU; }
                    let sign = if axis.dot(fwd) > 0.0 { -1.0 } else { 1.0 };
                    return (da.to_degrees() * sign).clamp(-45.0, 45.0);
                }
                (dx_px - dy_px) * 0.45
            };

            let move_delta: Option<Vec3> = match handle {
                GizmoHandle::MoveX => Some(Vec3::X * axis_drag_amount(Vec3::X)),
                GizmoHandle::MoveY => Some(Vec3::Y * axis_drag_amount(Vec3::Y)),
                GizmoHandle::MoveZ => Some(Vec3::Z * axis_drag_amount(Vec3::Z)),
                GizmoHandle::MoveXY => Some(plane_drag_delta(Vec3::Z)),
                GizmoHandle::MoveXZ => Some(plane_drag_delta(Vec3::Y)),
                GizmoHandle::MoveYZ => Some(plane_drag_delta(Vec3::X)),
                GizmoHandle::MoveFree => Some(plane_drag_delta(fwd)),
                _ => None,
            };

            let scale_factors: Option<Vec3> = match handle {
                GizmoHandle::ScaleX => {
                    let f = (1.0 + axis_drag_amount(Vec3::X) * 0.65).clamp(0.25, 4.0);
                    Some(Vec3::new(f, 1.0, 1.0))
                }
                GizmoHandle::ScaleY => {
                    let f = (1.0 + axis_drag_amount(Vec3::Y) * 0.65).clamp(0.25, 4.0);
                    Some(Vec3::new(1.0, f, 1.0))
                }
                GizmoHandle::ScaleZ => {
                    let f = (1.0 + axis_drag_amount(Vec3::Z) * 0.65).clamp(0.25, 4.0);
                    Some(Vec3::new(1.0, 1.0, f))
                }
                GizmoHandle::ScaleXY => {
                    let f = (1.0 + (dx_px - dy_px) * 0.0045).clamp(0.25, 4.0);
                    Some(Vec3::new(f, f, 1.0))
                }
                GizmoHandle::ScaleXZ => {
                    let f = (1.0 + (dx_px - dy_px) * 0.0045).clamp(0.25, 4.0);
                    Some(Vec3::new(f, 1.0, f))
                }
                GizmoHandle::ScaleYZ => {
                    let f = (1.0 + (dx_px - dy_px) * 0.0045).clamp(0.25, 4.0);
                    Some(Vec3::new(1.0, f, f))
                }
                GizmoHandle::ScaleUniform => {
                    let f = (1.0 + (dx_px - dy_px) * 0.0045).clamp(0.25, 4.0);
                    Some(Vec3::new(f, f, f))
                }
                _ => None,
            };

            let rot_delta_deg: Option<Vec3> = match handle {
                GizmoHandle::RotateX => Some(Vec3::new(ring_angle_deg(Vec3::X), 0.0, 0.0)),
                GizmoHandle::RotateY => Some(Vec3::new(0.0, ring_angle_deg(Vec3::Y), 0.0)),
                GizmoHandle::RotateZ => Some(Vec3::new(0.0, 0.0, ring_angle_deg(Vec3::Z))),
                GizmoHandle::RotateView => Some(Vec3::new(dy_px * 0.45, dx_px * 0.45, 0.0)),
                _ => None,
            };

            if mode == "edit" && (!app.selected_verts.is_empty() || !app.selected_faces.is_empty()) {
                let mut target_verts: HashSet<usize> = app.selected_verts.clone();
                if target_verts.is_empty() {
                    if let Some(obj) = app.scene.selected() {
                        for &fi in &app.selected_faces {
                            if let Some(face) = obj.mesh.faces.get(fi) {
                                for &vi in face { target_verts.insert(vi); }
                            }
                        }
                    }
                }
                if let Some(obj) = app.scene.selected_mut() {
                    if let Some(md) = move_delta {
                        for &vi in &target_verts {
                            if let Some(v) = obj.mesh.vertices.get_mut(vi) {
                                *v += md;
                            }
                        }
                    } else if let Some(sf) = scale_factors {
                        let mut center = Vec3::ZERO;
                        for &vi in &target_verts {
                            if let Some(&v) = obj.mesh.vertices.get(vi) { center += v; }
                        }
                        if !target_verts.is_empty() {
                            center = center * (1.0 / target_verts.len() as f32);
                            for &vi in &target_verts {
                                if let Some(v) = obj.mesh.vertices.get_mut(vi) {
                                    let d = *v - center;
                                    *v = center + Vec3::new(d.x * sf.x, d.y * sf.y, d.z * sf.z);
                                }
                            }
                        }
                    }
                }
                app.rebuild_buffers();
                return 1;
            }

            if mode == "rig" {
                let bi_opt = app.selected_bone;
                if let Some(obj) = app.scene.selected_mut() {
                    if !obj.skeleton.bones.is_empty() {
                        let bi = bi_opt.unwrap_or(0).min(obj.skeleton.bones.len() - 1);
                        if let Some(md) = move_delta {
                            let old_tail = obj.skeleton.bones[bi].rest_tail;
                            obj.skeleton.bones[bi].rest_tail += md;
                            // Keep connected child bones attached to parent tail (Blender style)
                            for ci in 0..obj.skeleton.bones.len() {
                                if obj.skeleton.bones[ci].parent == Some(bi)
                                    && obj.skeleton.bones[ci].rest_head.distance(old_tail) < 0.08
                                {
                                    obj.skeleton.bones[ci].rest_head += md;
                                }
                            }
                            obj.skeleton.auto_weight_mesh(&mut obj.mesh);
                        } else if let Some(rd) = rot_delta_deg {
                            obj.skeleton.bones[bi].local_rotation_deg += rd;
                        }
                        app.rebuild_buffers();
                        return 1;
                    }
                }
            }

            let sel_ids = app.scene.all_selected_ids();
            if !sel_ids.is_empty() {
                for obj in &mut app.scene.objects {
                    if !sel_ids.contains(&obj.id) { continue; }
                    if let Some(md) = move_delta {
                        obj.transform.position += md;
                    } else if let Some(rd) = rot_delta_deg {
                        obj.transform.rotation_deg += rd;
                    } else if let Some(sf) = scale_factors {
                        obj.transform.scale = Vec3::new(
                            (obj.transform.scale.x * sf.x).clamp(0.01, 200.0),
                            (obj.transform.scale.y * sf.y).clamp(0.01, 200.0),
                            (obj.transform.scale.z * sf.z).clamp(0.01, 200.0),
                        );
                    }
                }
                app.rebuild_buffers();
            }
            return 1;
        }
        if phase == 2 {
            app.gizmo_axis_lock = None;
            app.last_touch_ndc = None;
            app.auto_key_selected_if_enabled();
            app.rebuild_buffers();
            return 1;
        }
        return 1;
    }

    // 1c. Edit Mode & Paint Mode Live 3D Painting (Bucket Fill, Brush, Smudge, Erase, Eyedropper)
    let is_edit_paint_tool = matches!(
        tool.as_str(),
        "edit_paint_bucket" | "edit_paint_brush" | "edit_paint_smudge" | "edit_paint_erase" | "edit_paint_eyedrop"
    );
    if mode == "paint" && is_edit_paint_tool {
        if let Some((hit_id, fi, hit_pt, _)) = app.raycast_scene_face(orig, dir) {
            let col = app.paint_color;
            let rad = app.brush_radius;
            match tool.as_str() {
                "edit_paint_bucket" if phase == 0 => {
                    let use_sel = mode == "edit"
                        && app.scene.selected_id == Some(hit_id)
                        && app.selected_faces.contains(&fi);
                    let sel_faces: Vec<usize> = if use_sel {
                        app.selected_faces.iter().copied().collect()
                    } else {
                        Vec::new()
                    };
                    app.scene.selected_id = Some(hit_id);
                    app.scene.push_undo("Bucket Paint Faces");
                    if let Some(obj) = app.scene.objects.iter_mut().find(|o| o.id == hit_id) {
                        if use_sel && !sel_faces.is_empty() {
                            material::paint_faces(&mut obj.mesh, &sel_faces, col, 1.0, true);
                        } else {
                            material::paint_bucket_flood(&mut obj.mesh, fi, col, 1.0, 45.0, 0.18);
                        }
                        app.rebuild_buffers();
                    }
                    return 1;
                }
                "edit_paint_eyedrop" if phase == 0 => {
                    if let Some(obj) = app.scene.objects.iter().find(|o| o.id == hit_id) {
                        if let Some(vc) = material::sample_face_color(&obj.mesh, fi) {
                            let bc = obj.material.base_color;
                            app.paint_color = Color::rgb(
                                (vc.r * bc.r).clamp(0.0, 1.0),
                                (vc.g * bc.g).clamp(0.0, 1.0),
                                (vc.b * bc.b).clamp(0.0, 1.0),
                            );
                        }
                    }
                    return 1;
                }
                "edit_paint_brush" | "edit_paint_smudge" | "edit_paint_erase" if phase == 0 || phase == 1 => {
                    if phase == 0 {
                        app.scene.selected_id = Some(hit_id);
                        let label = match tool.as_str() {
                            "edit_paint_smudge" => "Smudge Paint Stroke",
                            "edit_paint_erase" => "Erase Paint Stroke",
                            _ => "Brush Paint Stroke",
                        };
                        app.scene.push_undo(label);
                    }
                    if let Some(obj) = app.scene.objects.iter_mut().find(|o| o.id == hit_id) {
                        let local_hit = hit_pt - obj.transform.position;
                        match tool.as_str() {
                            "edit_paint_smudge" => {
                                material::paint_smudge_vertices(&mut obj.mesh, local_hit, rad, 0.55);
                            }
                            "edit_paint_erase" => {
                                material::paint_erase_vertices(&mut obj.mesh, local_hit, rad, 0.80);
                            }
                            _ => {
                                material::paint_vertices(&mut obj.mesh, local_hit, rad, col, 0.72);
                            }
                        }
                        app.rebuild_buffers();
                    }
                    return 1;
                }
                _ => return 1,
            }
        }
        return 0;
    }

    // 2. Edit Mode Real Per-Element Selection (Face / Edge / Vertex)
    if mode == "edit" && phase == 0 {
        match app.sub_select_mode.as_str() {
            "vert" => {
                if let Some(vi) = app.pick_closest_vertex_ndc(ndc_x, ndc_y, aspect) {
                    if !app.selected_verts.remove(&vi) {
                        app.selected_verts.insert(vi);
                    }
                    app.rebuild_buffers();
                    return 0;
                }
            }
            "edge" => {
                if let Some((a, b)) = app.pick_closest_edge_ndc(ndc_x, ndc_y, aspect) {
                    if app.selected_verts.contains(&a) && app.selected_verts.contains(&b) {
                        app.selected_verts.remove(&a);
                        app.selected_verts.remove(&b);
                    } else {
                        app.selected_verts.insert(a);
                        app.selected_verts.insert(b);
                    }
                    app.rebuild_buffers();
                    return 0;
                }
            }
            _ => {
                if let Some((hit_id, fi, _, _)) = app.raycast_scene_face(orig, dir) {
                    if app.scene.selected_id == Some(hit_id) {
                        if !app.selected_faces.remove(&fi) {
                            app.selected_faces.insert(fi);
                        }
                    } else {
                        app.scene.selected_id = Some(hit_id);
                        app.clear_sub_selection();
                        app.selected_faces.insert(fi);
                    }
                    app.rebuild_buffers();
                    return 0;
                }
            }
        }
        return 0;
    }

    // 2b. Rig Mode: Blender-style Bone Select (tap) & Draw/Extrude Bone (tap or drag Head->Tail)
    if mode == "rig" && (tool == "bone_select" || tool == "bone_place") {
        let vp = app.camera.view_proj(aspect);
        if tool == "bone_select" && phase == 0 {
            let mut best_bi: Option<usize> = None;
            let mut best_d = 0.22f32;
            if let Some(obj) = app.scene.selected() {
                let m = obj.transform.matrix();
                let segs = obj.skeleton.posed_segments(None);
                for (bi, &(lh, lt)) in segs.iter().enumerate() {
                    for pt in [lh, (lh + lt) * 0.5, lt] {
                        let wp = m.transform_point(pt);
                        let mvp = vp.m;
                        let cx = mvp[0][0]*wp.x + mvp[1][0]*wp.y + mvp[2][0]*wp.z + mvp[3][0];
                        let cy = mvp[0][1]*wp.x + mvp[1][1]*wp.y + mvp[2][1]*wp.z + mvp[3][1];
                        let cw = mvp[0][3]*wp.x + mvp[1][3]*wp.y + mvp[2][3]*wp.z + mvp[3][3];
                        if cw > 1e-4 {
                            let (px, py) = (cx / cw, cy / cw);
                            let d = ((px - ndc_x).powi(2) + (py - ndc_y).powi(2)).sqrt();
                            if d < best_d {
                                best_d = d;
                                best_bi = Some(bi);
                            }
                        }
                    }
                }
            }
            if let Some(bi) = best_bi {
                app.selected_bone = Some(bi);
                app.rebuild_buffers();
                return 1;
            }
        } else if tool == "bone_place" {
            // Auto-select first renderable mesh if nothing (or a non-mesh) is selected
            let need_mesh = app.scene.selected().map(|o| !o.is_renderable_mesh()).unwrap_or(true);
            if need_mesh {
                if let Some(mid) = app.scene.objects.iter().find(|o| o.visible && o.is_renderable_mesh()).map(|o| o.id) {
                    app.scene.select_single(mid);
                }
            }
            let eye = app.camera.eye();
            let fwd = (app.camera.target - eye).normalize();
            let center = app.scene.selected().map(|o| o.transform.position).unwrap_or(Vec3::ZERO);
            let denom = dir.dot(fwd);
            if denom.abs() > 1e-4 {
                let t_hit = (center - orig).dot(fwd) / denom;
                if t_hit > 0.05 && t_hit < 120.0 {
                    let world_pt = orig + dir * t_hit;
                    if phase == 0 {
                        app.scene.push_undo("Draw Bone");
                        let cur_bi = app.selected_bone;
                        if let Some(obj) = app.scene.selected_mut() {
                            let local_pt = world_pt - obj.transform.position;
                            let new_idx = if obj.skeleton.bones.is_empty() {
                                let tail = local_pt + Vec3::new(0.0, 0.65, 0.0);
                                obj.skeleton.add_bone("Root", None, local_pt, tail)
                            } else {
                                let parent = cur_bi.unwrap_or(obj.skeleton.bones.len() - 1).min(obj.skeleton.bones.len() - 1);
                                let head = obj.skeleton.bones[parent].rest_tail;
                                let tail = if local_pt.distance(head) < 0.12 {
                                    let pdir = obj.skeleton.bones[parent].rest_tail - obj.skeleton.bones[parent].rest_head;
                                    let d = if pdir.length() > 1e-3 { pdir.normalize() * 0.55 } else { Vec3::new(0.0, 0.55, 0.0) };
                                    head + d
                                } else {
                                    local_pt
                                };
                                let name = format!("Bone_{}", obj.skeleton.bones.len() + 1);
                                obj.skeleton.add_bone(name, Some(parent), head, tail)
                            };
                            obj.skeleton.auto_weight_mesh(&mut obj.mesh);
                            app.selected_bone = Some(new_idx);
                            app.rebuild_buffers();
                            return 1;
                        }
                    } else if phase == 1 {
                        if let Some(bi) = app.selected_bone {
                            if let Some(obj) = app.scene.selected_mut() {
                                if let Some(bone) = obj.skeleton.bones.get_mut(bi) {
                                    let local_pt = world_pt - obj.transform.position;
                                    if local_pt.distance(bone.rest_head) > 0.08 {
                                        bone.rest_tail = local_pt;
                                    }
                                }
                                app.rebuild_buffers();
                                return 1;
                            }
                        }
                    } else if phase == 2 {
                        if let Some(obj) = app.scene.selected_mut() {
                            obj.skeleton.auto_weight_mesh(&mut obj.mesh);
                            app.rebuild_buffers();
                        }
                        return 1;
                    }
                }
            }
            if phase == 1 || phase == 2 {
                return 1;
            }
        }
    }

    // 3. Object / Animate Mode tap-to-select (meshes + Camera/Light helper objects)
    if (mode == "object" || mode == "animate") && tool == "select" && phase == 0 {
        if let Some(hid) = app.pick_helper_object_ndc(ndc_x, ndc_y, aspect) {
            app.scene.select_single(hid);
            app.clear_sub_selection();
            app.rebuild_buffers();
        } else if let Some((hit_id, _, _, _)) = app.raycast_scene_face(orig, dir) {
            app.scene.select_single(hit_id);
            app.clear_sub_selection();
            app.rebuild_buffers();
        }
        return 0;
    }

    // 4. Live Sculpting on 3D Mesh
    if mode == "sculpt" {
        if let Some((hit_id, _, hit_pt, _)) = app.raycast_scene_face(orig, dir) {
            if phase == 0 {
                app.scene.selected_id = Some(hit_id);
                app.scene.push_undo("Sculpt Stroke");
            }
            let kind = match tool.as_str() {
                "brush_inflate" => SculptBrushKind::Inflate,
                "brush_grab" => SculptBrushKind::Grab,
                "brush_smooth" => SculptBrushKind::Smooth,
                "brush_flatten" => SculptBrushKind::Flatten,
                "brush_crease" => SculptBrushKind::Crease,
                _ => SculptBrushKind::Clay,
            };
            let eye = app.camera.eye();
            let fwd = (app.camera.target - eye).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd).normalize();
            let drag_world = right * (dx_px * 0.006) + up * (-dy_px * 0.006);
            let sym = app.symmetry_x;
            let rad = app.brush_radius;

            if let Some(obj) = app.scene.objects.iter_mut().find(|o| o.id == hit_id) {
                let local_hit = hit_pt - obj.transform.position;
                if obj.mesh.vertices.len() < 80 {
                    obj.mesh = poly_ops::subdivide_catmull_clark(&obj.mesh, 2);
                    obj.smooth_shaded = true;
                }
                sculpt::apply_stroke(
                    &mut obj.mesh,
                    local_hit,
                    drag_world,
                    SculptBrush {
                        kind,
                        radius: rad,
                        strength: if kind == SculptBrushKind::Grab { 0.85 } else { 0.14 },
                        symmetry_x: sym,
                        invert: false,
                    },
                );
                app.rebuild_buffers();
            }
            return 1;
        }
        return 0;
    }

    // 5. Live 3D Vertex Paint
    if mode == "paint" {
        if let Some((hit_id, _, hit_pt, _)) = app.raycast_scene_face(orig, dir) {
            if phase == 0 {
                app.scene.selected_id = Some(hit_id);
                app.scene.push_undo("Paint Stroke");
            }
            let col = app.paint_color;
            let rad = app.brush_radius;
            if let Some(obj) = app.scene.objects.iter_mut().find(|o| o.id == hit_id) {
                let local_hit = hit_pt - obj.transform.position;
                material::paint_vertices(&mut obj.mesh, local_hit, rad, col, 0.70);
                app.rebuild_buffers();
            }
            return 1;
        }
        return 0;
    }

    // 6. Live Voxel Place / Erase on ground plane
    if mode == "voxel" && (tool == "voxel_add" || tool == "voxel_remove") && phase == 0 {
        if dir.y.abs() > 1e-4 {
            let t = -orig.y / dir.y;
            if t > 0.0 && t < 30.0 {
                let p = orig + dir * t;
                let s = app.scene.voxel_grid.voxel_size;
                let gx = (p.x / s).floor() as i32;
                let gz = (p.z / s).floor() as i32;
                if tool == "voxel_add" {
                    let col = app.paint_color;
                    app.scene.voxel_grid.set(gx, 0, gz, col, true);
                } else {
                    app.scene.voxel_grid.remove(gx, 0, gz);
                }
                let baked = app.scene.voxel_grid.to_mesh();
                if let Some(obj) = app.scene.objects.iter_mut().find(|o| o.name == "Voxel_Live") {
                    obj.mesh = baked;
                } else {
                    app.scene.add_object("Voxel_Live", baked);
                }
                app.rebuild_buffers();
                return 1;
            }
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_get_camera_vp(aspect: f32, out_mat16: *mut f32) {
    if out_mat16.is_null() { return; }
    let app = state().lock().unwrap();
    let vp = app.camera.view_proj(aspect.max(0.1));
    let out = slice::from_raw_parts_mut(out_mat16, 16);
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = vp.m[col][row];
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_get_camera_eye(out_xyz3: *mut f32) {
    if out_xyz3.is_null() { return; }
    let app = state().lock().unwrap();
    let eye = app.camera.eye();
    let out = slice::from_raw_parts_mut(out_xyz3, 3);
    out[0] = eye.x;
    out[1] = eye.y;
    out[2] = eye.z;
}

// ========================== EXPLORER / INSPECTOR APIs ==========================

#[no_mangle]
pub extern "C" fn forgemesh_scene_hierarchy_json() -> *mut c_char {
    let app = state().lock().unwrap();
    let mut total_verts = 0usize;
    let mut total_faces = 0usize;
    let mut total_tris = 0usize;
    let mut objs_json = Vec::with_capacity(app.scene.objects.len());

    for obj in &app.scene.objects {
        let v = obj.mesh.vertices.len();
        let f = obj.mesh.faces.len();
        let tr = obj.mesh.triangulate().len();
        if obj.visible {
            total_verts += v;
            total_faces += f;
            total_tris += tr;
        }
        let sel = app.scene.is_selected(obj.id);
        let p = obj.transform.position;
        let r = obj.transform.rotation_deg;
        let s = obj.transform.scale;
        let c = obj.material.base_color;
        let em = obj.material.emissive;
        let kcount = obj.anim_track.keyframes.len();
        let pid_json = obj.parent_id.map(|pid| pid.to_string()).unwrap_or_else(|| "null".into());
        objs_json.push(format!(
            r#"{{"id":{},"name":"{}","kind":"{}","parent_id":{},"visible":{},"selected":{},"smooth":{},"has_texture":{},"verts":{},"faces":{},"tris":{},"keys":{},"fov":{:.1},"intensity":{:.2},"pos":[{:.3},{:.3},{:.3}],"rot":[{:.2},{:.2},{:.2}],"scale":[{:.3},{:.3},{:.3}],"color":[{:.3},{:.3},{:.3}],"emissive":[{:.3},{:.3},{:.3}],"metallic":{:.3},"roughness":{:.3}}}"#,
            obj.id, escape_json(&obj.name), obj.kind.as_str(), pid_json, obj.visible, sel, obj.smooth_shaded, obj.has_custom_texture,
            v, f, tr, kcount, obj.camera_fov_deg, obj.light_intensity,
            p.x, p.y, p.z, r.x, r.y, r.z, s.x, s.y, s.z,
            c.r, c.g, c.b, em.r, em.g, em.b, obj.material.metallic, obj.material.roughness
        ));
    }

    let sel_id = app.scene.selected_id.map(|i| i.to_string()).unwrap_or_else(|| "null".into());
    let active_cam_json = app.scene.active_camera_object().map(|c| c.id.to_string()).unwrap_or_else(|| "null".into());
    let sel_count = app.scene.all_selected_ids().len();
    let (sel_shader, sel_shader_scale, sel_emissive, mods_json, sk_json, fc_json) =
        if let Some(o) = app.scene.selected() {
            let ms: Vec<String> = o.modifiers.iter().map(|m| {
                format!(r#"{{"name":"{}","enabled":{}}}"#, m.kind.label(), m.enabled)
            }).collect();
            let sks: Vec<String> = o.shape_keys.iter().map(|s| {
                format!(r#"{{"name":"{}","weight":{:.2}}}"#, s.name, s.weight)
            }).collect();
            let fcs: Vec<String> = o.anim_track.keyframes.iter().map(|k| {
                format!(r#"{{"f":{},"x":{:.3},"y":{:.3},"z":{:.3}}}"#, k.frame, k.position.x, k.position.y, k.position.z)
            }).collect();
            let em = o.material.emissive.r > 0.01 || o.material.emissive.g > 0.01 || o.material.emissive.b > 0.01;
            (o.material.shader.as_str(), o.material.shader_scale, em, ms.join(","), sks.join(","), fcs.join(","))
        } else {
            ("Solid", 4.0f32, false, String::new(), String::new(), String::new())
        };
    let (sel_p_type, sel_p_shape, sel_p_mass, sel_p_bounce, sel_p_fric) =
        if let Some(o) = app.scene.selected() {
            (
                o.physics.body_type.as_str(),
                o.physics.shape.as_str(),
                o.physics.mass,
                o.physics.bounciness,
                o.physics.friction,
            )
        } else {
            ("None", "Auto", 1.0f32, 0.35f32, 0.50f32)
        };
    let phys_active_count = forgemesh_core::physics::active_body_count(&app.scene);
    let json = format!(
        r#"{{"selected_id":{},"selected_count":{},"active_camera_id":{},"camera_pov":{},"knife_active":{},"knife_mid":{},"knife_axis":{},"knife_angle":{},"knife_thru":{},"mode":"{}","sub_select":"{}","shading_mode":{},"sel_faces":{},"sel_verts":{},"total_verts":{},"total_faces":{},"total_tris":{},"frame":{:.0},"total_frames":{},"fps":{:.0},"playing":{},"physics_live":{},"phys_gravity":{:.2},"phys_floor":{},"phys_active_count":{},"sel_phys_type":"{}","sel_phys_shape":"{}","sel_phys_mass":{:.2},"sel_phys_bounce":{:.2},"sel_phys_friction":{:.2},"sel_shader":"{}","sel_shader_scale":{:.1},"sel_emissive":{},"sel_modifiers":[{}],"sel_shapekeys":[{}],"sel_fcurves":[{}],"objects":[{}]}}"#,
        sel_id, sel_count, active_cam_json, app.camera_pov_mode,
        app.active_tool == "knife",
        app.knife_mid_snap,
        app.knife_axis_lock.map(|a| a as i32).unwrap_or(-1),
        app.knife_angle_snap,
        app.knife_cut_through,
        app.workspace_mode, app.sub_select_mode, app.shading_mode,
        app.selected_faces.len(), app.selected_verts.len(),
        total_verts, total_faces, total_tris,
        app.scene.timeline.current_frame, app.scene.timeline.end_frame.max(2),
        app.scene.timeline.fps, app.anim_playing,
        app.physics_live, app.scene.physics.gravity.y, app.scene.physics.floor_enabled, phys_active_count,
        sel_p_type, sel_p_shape, sel_p_mass, sel_p_bounce, sel_p_fric,
        sel_shader, sel_shader_scale, sel_emissive, mods_json, sk_json, fc_json,
        objs_json.join(",")
    );
    CString::new(json).unwrap().into_raw()
}

#[no_mangle]
pub extern "C" fn forgemesh_select_object(id: u64) -> i32 {
    let mut app = state().lock().unwrap();
    if app.scene.objects.iter().any(|o| o.id == id) {
        app.scene.select_single(id);
        app.clear_sub_selection();
        app.rebuild_buffers();
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_toggle_select_object(id: u64) -> i32 {
    let mut app = state().lock().unwrap();
    let on = app.scene.toggle_select(id);
    app.clear_sub_selection();
    app.rebuild_buffers();
    if on { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn forgemesh_select_all_objects() -> i32 {
    let mut app = state().lock().unwrap();
    app.scene.select_all_objects();
    let n = app.scene.selected_ids.len();
    app.clear_sub_selection();
    app.rebuild_buffers();
    n as i32
}

#[no_mangle]
pub extern "C" fn forgemesh_clear_selection() -> i32 {
    let mut app = state().lock().unwrap();
    app.scene.clear_selection();
    app.clear_sub_selection();
    app.rebuild_buffers();
    1
}

#[no_mangle]
pub extern "C" fn forgemesh_lighting_json() -> *mut c_char {
    let app = state().lock().unwrap();
    let l = &app.scene.lighting;
    let rs = &app.scene.render_settings;
    let lights_json: Vec<String> = l.lights.iter().map(|li| {
        format!(
            r#"{{"id":{},"name":"{}","kind":"{}","enabled":{},"intensity":{:.2},"color":[{:.2},{:.2},{:.2}],"pos":[{:.1},{:.1},{:.1}]}}"#,
            li.id, escape_json(&li.name), li.kind.as_str(), li.enabled, li.intensity,
            li.color[0], li.color[1], li.color[2], li.position.x, li.position.y, li.position.z
        )
    }).collect();
    let json = format!(
        r#"{{"env_preset":{},"env_name":"{}","exposure":{:.2},"ibl":{:.2},"ao":{:.2},"sun_az":{:.0},"res_preset":{},"res_label":"{}","transparent_bg":{},"clay_pass":{},"wireframe_pass":{},"show_grid":{},"lights":[{}]}}"#,
        l.env_preset, l.env_name(), l.exposure, l.ibl_strength, l.ao_strength, l.sun_azimuth_deg,
        rs.res_preset, rs.res_label(), rs.transparent_bg, rs.clay_pass, rs.wireframe_pass, rs.show_grid,
        lights_json.join(",")
    );
    CString::new(json).unwrap().into_raw()
}

#[no_mangle]
pub extern "C" fn forgemesh_toggle_light(id: u64) -> i32 {
    let mut app = state().lock().unwrap();
    if let Some(li) = app.scene.lighting.lights.iter_mut().find(|x| x.id == id) {
        li.enabled = !li.enabled;
        let on = li.enabled;
        app.rebuild_buffers();
        if on { 1 } else { 0 }
    } else { -1 }
}

#[no_mangle]
pub extern "C" fn forgemesh_cycle_light_color(id: u64) -> i32 {
    let mut app = state().lock().unwrap();
    let palette: [[f32; 3]; 6] = [
        [1.0, 0.96, 0.90], // Warm Daylight
        [0.68, 0.84, 1.0], // Cool Sky
        [1.0, 0.62, 0.28], // Golden Sunset
        [0.28, 0.88, 0.96], // Studio Cyan
        [0.98, 0.36, 0.56], // Neon Rose
        [1.0, 1.0, 1.0],   // Pure White
    ];
    if let Some(li) = app.scene.lighting.lights.iter_mut().find(|x| x.id == id) {
        let mut best_i = 0usize;
        let mut best_d = f32::MAX;
        for (i, c) in palette.iter().enumerate() {
            let d = (li.color[0] - c[0]).abs() + (li.color[1] - c[1]).abs() + (li.color[2] - c[2]).abs();
            if d < best_d { best_d = d; best_i = i; }
        }
        li.color = palette[(best_i + 1) % palette.len()];
        app.rebuild_buffers();
        1
    } else { 0 }
}

#[no_mangle]
pub extern "C" fn forgemesh_step_light_intensity(id: u64, delta: f32) -> i32 {
    let mut app = state().lock().unwrap();
    if let Some(li) = app.scene.lighting.lights.iter_mut().find(|x| x.id == id) {
        li.intensity = (li.intensity + delta).clamp(0.1, 8.0);
        app.rebuild_buffers();
        1
    } else { 0 }
}

#[no_mangle]
pub extern "C" fn forgemesh_rig_json() -> *mut c_char {
    let app = state().lock().unwrap();
    if let Some(obj) = app.scene.selected() {
        let sel_b = app.selected_bone.map(|i| i as i32).unwrap_or(-1);
        let bones_json: Vec<String> = obj.skeleton.bones.iter().enumerate().map(|(i, b)| {
            let p_idx = b.parent.map(|p| p as i32).unwrap_or(-1);
            // Compute hierarchy depth
            let mut depth = 0i32;
            let mut cur = b.parent;
            while let Some(pi) = cur {
                depth += 1;
                cur = obj.skeleton.bones.get(pi).and_then(|x| x.parent);
                if depth > 12 { break; }
            }
            format!(
                r#"{{"index":{},"name":"{}","parent":{},"depth":{},"head":[{:.2},{:.2},{:.2}],"tail":[{:.2},{:.2},{:.2}],"rot":[{:.1},{:.1},{:.1}]}}"#,
                i, escape_json(&b.name), p_idx, depth,
                b.rest_head.x, b.rest_head.y, b.rest_head.z,
                b.rest_tail.x, b.rest_tail.y, b.rest_tail.z,
                b.local_rotation_deg.x, b.local_rotation_deg.y, b.local_rotation_deg.z
            )
        }).collect();
        let json = format!(
            r#"{{"object_name":"{}","selected_bone":{},"bone_count":{},"bones":[{}]}}"#,
            escape_json(&obj.name), sel_b, obj.skeleton.bones.len(), bones_json.join(",")
        );
        CString::new(json).unwrap().into_raw()
    } else {
        CString::new(r#"{"object_name":"","selected_bone":-1,"bone_count":0,"bones":[]}"#).unwrap().into_raw()
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_select_bone(idx: i32) -> i32 {
    let mut app = state().lock().unwrap();
    let count = app.scene.selected().map(|o| o.skeleton.bones.len()).unwrap_or(0);
    if idx >= 0 && (idx as usize) < count {
        app.selected_bone = Some(idx as usize);
        app.rebuild_buffers();
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_set_bone_pose(idx: i32, rx: f32, ry: f32, rz: f32) -> i32 {
    let mut app = state().lock().unwrap();
    if idx < 0 { return 0; }
    let bi = idx as usize;
    if let Some(obj) = app.scene.selected_mut() {
        if let Some(b) = obj.skeleton.bones.get_mut(bi) {
            b.local_rotation_deg = Vec3::new(rx, ry, rz);
            app.rebuild_buffers();
            return 1;
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn forgemesh_set_bone_tail(idx: i32, tx: f32, ty: f32, tz: f32) -> i32 {
    let mut app = state().lock().unwrap();
    if idx < 0 { return 0; }
    let bi = idx as usize;
    if let Some(obj) = app.scene.selected_mut() {
        if let Some(b) = obj.skeleton.bones.get_mut(bi) {
            b.rest_tail = Vec3::new(tx, ty, tz);
            obj.skeleton.auto_weight_mesh(&mut obj.mesh);
            app.rebuild_buffers();
            return 1;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_copy_uv_wireframe(dst: *mut f32, cap: usize) -> usize {
    let app = state().lock().unwrap();
    let mut buf: Vec<f32> = Vec::new();
    if let Some(obj) = app.scene.selected() {
        for (a, b) in obj.mesh.unique_edges() {
            if let (Some(&ua), Some(&ub)) = (obj.mesh.uvs.get(a), obj.mesh.uvs.get(b)) {
                buf.extend_from_slice(&[ua.x, ua.y, ub.x, ub.y]);
            }
        }
    }
    let n = buf.len().min(cap);
    if !dst.is_null() && n > 0 {
        std::ptr::copy_nonoverlapping(buf.as_ptr(), dst, n);
    }
    buf.len()
}

#[no_mangle]
pub extern "C" fn forgemesh_transform_uv(du: f32, dv: f32, rot_deg: f32, scale: f32) -> i32 {
    let mut app = state().lock().unwrap();
    if let Some(obj) = app.scene.selected_mut() {
        obj.mesh.uv_transform(du, dv, rot_deg, scale);
        app.rebuild_buffers();
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_toggle_visibility(id: u64) -> i32 {
    let mut app = state().lock().unwrap();
    if let Some(o) = app.scene.objects.iter_mut().find(|o| o.id == id) {
        o.visible = !o.visible;
        let v = if o.visible { 1 } else { 0 };
        app.rebuild_buffers();
        v
    } else {
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_rename_object(id: u64, name: *const c_char) -> i32 {
    if name.is_null() { return 0; }
    let s = CStr::from_ptr(name).to_str().unwrap_or("").trim();
    if s.is_empty() { return 0; }
    let mut app = state().lock().unwrap();
    if let Some(o) = app.scene.objects.iter_mut().find(|o| o.id == id) {
        o.name = s.to_string();
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_set_transform(
    id: u64, px: f32, py: f32, pz: f32, rx: f32, ry: f32, rz: f32, sx: f32, sy: f32, sz: f32,
) -> i32 {
    let mut app = state().lock().unwrap();
    if app.scene.objects.iter().any(|o| o.id == id) {
        app.scene.push_undo("Inspector Transform");
        let auto_key = app.scene.timeline.auto_key;
        let frame = app.scene.timeline.current_frame.round() as i32;
        let easing = app.scene.timeline.default_easing;
        if let Some(o) = app.scene.objects.iter_mut().find(|o| o.id == id) {
            o.transform.position = Vec3::new(px, py, pz);
            o.transform.rotation_deg = Vec3::new(rx, ry, rz);
            o.transform.scale = Vec3::new(sx.max(0.05), sy.max(0.05), sz.max(0.05));
            if auto_key {
                let tr = o.transform.clone();
                o.anim_track.insert_or_update(frame, &tr, easing);
            }
        }
        app.rebuild_buffers();
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_set_material(
    id: u64, r: f32, g: f32, b: f32, metallic: f32, roughness: f32,
) -> i32 {
    let mut app = state().lock().unwrap();
    if let Some(o) = app.scene.objects.iter_mut().find(|o| o.id == id) {
        o.material.base_color = Color::rgb(r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
        o.material.metallic = metallic.clamp(0.0, 1.0);
        o.material.roughness = roughness.clamp(0.05, 1.0);
        app.rebuild_buffers();
        1
    } else {
        0
    }
}

// ========================== UNIFIED ACTION DISPATCH ==========================

#[no_mangle]
pub unsafe extern "C" fn forgemesh_dispatch_action(action_id: *const c_char) -> *mut c_char {
    let id = if action_id.is_null() { "" } else { CStr::from_ptr(action_id).to_str().unwrap_or("") };
    let mut app = state().lock().unwrap();
    let res: Result<String, String> = match id {
        // Instant Blender Default Cube
        "new_default_cube" => { app.reset_to_default_cube(); Ok("New Scene (Default Cube)".into()) }

        // Viewport Shading Modes
        "shade_mode_solid" => { app.shading_mode = 0; Ok("Shading: Solid Studio PBR".into()) }
        "shade_mode_matcap" => { app.shading_mode = 1; Ok("Shading: MatCap Clay".into()) }
        "shade_mode_wire" => { app.shading_mode = 2; Ok("Shading: Wireframe".into()) }
        "shade_mode_xray" => { app.shading_mode = 3; Ok("Shading: X-Ray".into()) }

        // Camera Views (Blender Numpad 1/3/7/0)
        "cam_front" => { app.camera.yaw_deg = 0.0; app.camera.pitch_deg = 0.0; Ok("Front View (1)".into()) }
        "cam_right" => { app.camera.yaw_deg = 90.0; app.camera.pitch_deg = 0.0; Ok("Right View (3)".into()) }
        "cam_top" => { app.camera.yaw_deg = 0.0; app.camera.pitch_deg = 84.0; Ok("Top View (7)".into()) }
        "reset_camera" => { app.camera = default_blender_camera(); Ok("Perspective View".into()) }

        // Workspace Mode Switching
        "mode_object" => { app.workspace_mode = "object".into(); app.active_tool = "select".into(); app.clear_sub_selection(); app.scene.mode = EditMode::Poly; Ok("Object Mode".into()) }
        "mode_edit" => { app.workspace_mode = "edit".into(); app.active_tool = "select".into(); app.sub_select_mode = "face".into(); app.scene.mode = EditMode::Poly; Ok("Edit Mode (Tap Faces)".into()) }
        "mode_sculpt" => { app.workspace_mode = "sculpt".into(); app.active_tool = "brush_clay".into(); app.clear_sub_selection(); app.scene.mode = EditMode::Sculpt; Ok("Sculpt Mode".into()) }
        "mode_voxel" => { app.workspace_mode = "voxel".into(); app.active_tool = "voxel_add".into(); app.clear_sub_selection(); app.scene.mode = EditMode::Voxel; Ok("Voxel Mode".into()) }
        "mode_paint" => { app.workspace_mode = "paint".into(); app.active_tool = "edit_paint_brush".into(); app.clear_sub_selection(); app.scene.mode = EditMode::Paint; Ok("Coloring & Paint Mode".into()) }
        "mode_animate" => { app.workspace_mode = "animate".into(); app.active_tool = "move".into(); app.clear_sub_selection(); app.scene.mode = EditMode::Rig; Ok("Film Animator Mode".into()) }
        "mode_rig" => {
            app.workspace_mode = "rig".into();
            app.active_tool = "bone_place".into();
            app.clear_sub_selection();
            app.scene.mode = EditMode::Rig;
            if app.scene.selected().map(|o| !o.is_renderable_mesh()).unwrap_or(true) {
                if let Some(mid) = app.scene.objects.iter().find(|o| o.visible && o.is_renderable_mesh()).map(|o| o.id) {
                    app.scene.select_single(mid);
                }
            }
            if app.selected_bone.is_none() {
                if let Some(o) = app.scene.selected() {
                    if !o.skeleton.bones.is_empty() { app.selected_bone = Some(0); }
                }
            }
            Ok("Rig Mode (Tap/Drag to Draw Bone, or tap AddBone)".into())
        }
        "mode_render" => { app.workspace_mode = "render".into(); app.active_tool = "render_snap".into(); app.clear_sub_selection(); app.scene.mode = EditMode::Render; Ok("Render Mode".into()) }

        // Film Animator Transport, Keyframing, Camera Track, Onion Skin & Presets
        "anim_play" => {
            app.anim_playing = !app.anim_playing;
            Ok(if app.anim_playing {
                format!("Playing ({:.0} FPS)", app.scene.timeline.fps)
            } else {
                format!("Paused at F{:.0}", app.scene.timeline.current_frame)
            })
        }
        "anim_stop" => {
            app.anim_playing = false;
            let start = app.scene.timeline.start_frame as f32;
            app.evaluate_timeline_frame(start);
            Ok("Stopped -> Frame 1".into())
        }
        "anim_key_insert" => {
            let frame = app.scene.timeline.current_frame.round() as i32;
            let easing = app.scene.timeline.default_easing;
            app.scene.push_undo(format!("Insert Keyframe F{}", frame));
            if let Some(o) = app.scene.selected_mut() {
                let tr = o.transform.clone();
                o.anim_track.insert_or_update(frame, &tr, easing);
                Ok(format!("Keyframe {} @ F{} ({})", o.name, frame, easing.as_str()))
            } else {
                Err("No object selected".into())
            }
        }
        "anim_key_delete" => {
            let frame = app.scene.timeline.current_frame.round() as i32;
            app.scene.push_undo(format!("Delete Keyframe F{}", frame));
            if let Some(o) = app.scene.selected_mut() {
                if o.anim_track.remove_at(frame) {
                    Ok(format!("Deleted Keyframe @ F{}", frame))
                } else {
                    Err(format!("No keyframe at F{}", frame))
                }
            } else {
                Err("No object selected".into())
            }
        }
        "anim_key_prev" => {
            let cur = app.scene.timeline.current_frame.round() as i32;
            let target = app.scene.selected().and_then(|o| o.anim_track.prev_key(cur)).unwrap_or(app.scene.timeline.start_frame);
            app.anim_playing = false;
            app.evaluate_timeline_frame(target as f32);
            Ok(format!("Jumped to F{}", target))
        }
        "anim_key_next" => {
            let cur = app.scene.timeline.current_frame.round() as i32;
            let target = app.scene.selected().and_then(|o| o.anim_track.next_key(cur)).unwrap_or(app.scene.timeline.end_frame);
            app.anim_playing = false;
            app.evaluate_timeline_frame(target as f32);
            Ok(format!("Jumped to F{}", target))
        }
        "anim_auto_key" => {
            app.scene.timeline.auto_key = !app.scene.timeline.auto_key;
            Ok(if app.scene.timeline.auto_key { "Auto-Keying: ON (REC)".into() } else { "Auto-Keying: OFF".into() })
        }
        "anim_cam_key" => {
            let frame = app.scene.timeline.current_frame.round() as i32;
            let easing = app.scene.timeline.default_easing;
            let cam = app.camera;
            app.scene.timeline.camera_track.insert_or_update(frame, &cam, easing);
            Ok(format!("Camera Keyframe @ F{}", frame))
        }
        "anim_cam_track" => {
            app.scene.timeline.cam_track_enabled = !app.scene.timeline.cam_track_enabled;
            Ok(if app.scene.timeline.cam_track_enabled { "Film Camera Track: ON".into() } else { "Film Camera Track: OFF".into() })
        }
        "anim_onion" => {
            app.scene.timeline.onion_skin = !app.scene.timeline.onion_skin;
            Ok(if app.scene.timeline.onion_skin { "Onion Skinning: ON".into() } else { "Onion Skinning: OFF".into() })
        }
        "anim_cycle_fps" => {
            let next_fps = if app.scene.timeline.fps < 28.0 {
                30.0
            } else if app.scene.timeline.fps < 50.0 {
                60.0
            } else {
                24.0
            };
            app.scene.timeline.fps = next_fps;
            Ok(format!("Film Rate: {:.0} FPS", next_fps))
        }
        "anim_cycle_ease" => {
            app.scene.timeline.default_easing = app.scene.timeline.default_easing.cycle();
            Ok(format!("Easing Curve: {}", app.scene.timeline.default_easing.as_str()))
        }
        "anim_preset_turntable" => {
            let start = app.scene.timeline.start_frame;
            let end = app.scene.timeline.end_frame;
            app.scene.push_undo("Turntable 360 Preset");
            if let Some(o) = app.scene.selected_mut() {
                let base = o.transform.clone();
                o.anim_track.preset_turntable(&base, start, end);
                app.anim_playing = true;
                Ok("Applied Turntable 360° (Play)".into())
            } else { Err("No object selected".into()) }
        }
        "anim_preset_bounce" => {
            let start = app.scene.timeline.start_frame;
            let end = app.scene.timeline.end_frame;
            app.scene.push_undo("Bounce Preset");
            if let Some(o) = app.scene.selected_mut() {
                let base = o.transform.clone();
                o.anim_track.preset_bounce(&base, start, end);
                app.anim_playing = true;
                Ok("Applied Squash & Bounce (Play)".into())
            } else { Err("No object selected".into()) }
        }
        "anim_preset_float" => {
            let start = app.scene.timeline.start_frame;
            let end = app.scene.timeline.end_frame;
            app.scene.push_undo("Float Preset");
            if let Some(o) = app.scene.selected_mut() {
                let base = o.transform.clone();
                o.anim_track.preset_float(&base, start, end);
                app.anim_playing = true;
                Ok("Applied Cinematic Float (Play)".into())
            } else { Err("No object selected".into()) }
        }

        // Edit Mode Sub-Selection Toggles (1=Vert, 2=Edge, 3=Face, A=All)
        "sub_vert" => { app.sub_select_mode = "vert".into(); app.active_tool = "select".into(); app.selected_faces.clear(); Ok("Vertex Select (1)".into()) }
        "sub_edge" => { app.sub_select_mode = "edge".into(); app.active_tool = "select".into(); app.selected_faces.clear(); Ok("Edge Select (2)".into()) }
        "sub_face" => { app.sub_select_mode = "face".into(); app.active_tool = "select".into(); app.selected_verts.clear(); Ok("Face Select (3)".into()) }
        "select_all" => {
            if let Some(obj) = app.scene.selected() {
                if app.sub_select_mode == "face" {
                    if app.selected_faces.len() == obj.mesh.faces.len() {
                        app.selected_faces.clear();
                        Ok("Deselected All Faces".into())
                    } else {
                        app.selected_faces = (0..obj.mesh.faces.len()).collect();
                        Ok(format!("Selected All {} Faces", app.selected_faces.len()))
                    }
                } else {
                    if app.selected_verts.len() == obj.mesh.vertices.len() {
                        app.selected_verts.clear();
                        Ok("Deselected All Verts".into())
                    } else {
                        app.selected_verts = (0..obj.mesh.vertices.len()).collect();
                        Ok(format!("Selected All {} Verts", app.selected_verts.len()))
                    }
                }
            } else { Err("No object selected".into()) }
        }
        "delete_face" => {
            if app.selected_faces.is_empty() {
                Err("Tap a face first to delete".into())
            } else {
                app.scene.push_undo("Delete Faces");
                let del: HashSet<usize> = app.selected_faces.drain().collect();
                if let Some(o) = app.scene.selected_mut() {
                    let mut keep = Vec::new();
                    for (fi, f) in o.mesh.faces.iter().enumerate() {
                        if !del.contains(&fi) { keep.push(f.clone()); }
                    }
                    if keep.is_empty() {
                        Err("Cannot delete all faces".into())
                    } else {
                        o.mesh.faces = keep;
                        Ok(format!("Deleted {} face(s)", del.len()))
                    }
                } else { Err("No object selected".into()) }
            }
        }

        // Sticky Interactive Tools
        "select" | "gizmo" | "move" | "rotate" | "scale"
        | "brush_clay" | "brush_inflate" | "brush_grab" | "brush_smooth" | "brush_flatten" | "brush_crease"
        | "voxel_add" | "voxel_remove" => {
            app.active_tool = id.to_string(); app.knife_strokes.clear();
            Ok(format!("Tool: {}", id.replace('_', " ")))
        }
        "deselect" | "clear_selection" => { app.scene.clear_selection(); app.clear_sub_selection(); app.gizmo_axis_lock = None; Ok("Deselected".into()) }
        "toggle_sym_x" => { app.symmetry_x = !app.symmetry_x; Ok(if app.symmetry_x { "Symmetry X: ON".into() } else { "Symmetry X: OFF".into() }) }
        "brush_size_up" => { app.brush_radius = (app.brush_radius + 0.14).min(1.8); Ok(format!("Brush Radius: {:.2}", app.brush_radius)) }
        "brush_size_down" => { app.brush_radius = (app.brush_radius - 0.14).max(0.15); Ok(format!("Brush Radius: {:.2}", app.brush_radius)) }
        "sculpt_remesh" => {
            app.scene.push_undo("Voxel/Catmull Remesh");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh = poly_ops::subdivide_catmull_clark(&o.mesh, 1);
                o.smooth_shaded = true;
                Ok(format!("Remeshed ({} faces)", o.mesh.faces.len()))
            } else { Err("No object selected".into()) }
        }

        // Shift+A Add Primitives (Exact Blender Default Vertex & Face Counts)
        "add_plane" => { app.scene.push_undo("Add Plane"); app.scene.add_object("Plane", primitives::plane_default()); app.clear_sub_selection(); Ok("Added Plane (4v, 1f)".into()) }
        "add_cube" => { app.scene.push_undo("Add Cube"); app.scene.add_object("Cube", primitives::cube(1.6)); app.clear_sub_selection(); Ok("Added Cube (8v, 6f)".into()) }
        "add_circle" => { app.scene.push_undo("Add Circle"); app.scene.add_object("Circle", primitives::circle(1.0, 32)); app.clear_sub_selection(); Ok("Added Circle (32v)".into()) }
        "add_uv_sphere" => { app.scene.push_undo("Add UV Sphere"); let id = app.scene.add_object("UV_Sphere", primitives::uv_sphere(0.95, 32, 16)); if let Some(o) = app.scene.objects.iter_mut().find(|x| x.id == id) { o.smooth_shaded = true; } app.clear_sub_selection(); Ok("Added UV Sphere (482v, 512f)".into()) }
        "add_icosphere" => { app.scene.push_undo("Add Icosphere"); app.scene.add_object("Icosphere", primitives::icosphere(0.95, 1)); app.clear_sub_selection(); Ok("Added Icosphere (42v, 80f)".into()) }
        "add_cylinder" => { app.scene.push_undo("Add Cylinder"); app.scene.add_object("Cylinder", primitives::cylinder_default(0.75, 1.6)); app.clear_sub_selection(); Ok("Added Cylinder (32v, 32f)".into()) }
        "add_cone" => { app.scene.push_undo("Add Cone"); app.scene.add_object("Cone", primitives::cone_default(0.85, 1.6)); app.clear_sub_selection(); Ok("Added Cone (32v, 32f)".into()) }
        "add_torus" => { app.scene.push_undo("Add Torus"); let id = app.scene.add_object("Torus", primitives::torus_default(0.95, 0.30)); if let Some(o) = app.scene.objects.iter_mut().find(|x| x.id == id) { o.smooth_shaded = true; } app.clear_sub_selection(); Ok("Added Torus (1152v, 576f)".into()) }
        "add_grid" => { app.scene.push_undo("Add Grid"); app.scene.add_object("Grid", primitives::grid_default()); app.clear_sub_selection(); Ok("Added Grid (100v, 81f)".into()) }
        "add_monkey" => { app.scene.push_undo("Add Monkey"); let id = app.scene.add_object("Suzanne", primitives::monkey_head()); if let Some(o) = app.scene.objects.iter_mut().find(|x| x.id == id) { o.smooth_shaded = true; } app.clear_sub_selection(); Ok("Added Suzanne (507v, 500f)".into()) }
        "stud_brick" => { app.scene.push_undo("Add Stud Brick"); app.scene.add_object("Stud_Brick", primitives::stud_brick(2, 4, 0.6)); app.clear_sub_selection(); Ok("Added Stud Brick".into()) }
        "cad_gear" => { app.scene.push_undo("Add CAD Gear"); app.scene.add_object("CAD_Gear", cad::parametric_gear(12, 1.0, 0.24, 0.4)); app.clear_sub_selection(); Ok("Added CAD Gear".into()) }
        "cad_tube" => { app.scene.push_undo("Add CAD Tube"); app.scene.add_object("CAD_Tube", cad::parametric_tube(0.85, 0.55, 1.4, 24)); app.clear_sub_selection(); Ok("Added CAD Tube".into()) }

        // Object Ops & Shading
        "undo" => { app.clear_sub_selection(); dispatch(&mut app.scene, EditorAction::Undo) }
        "redo" => { app.clear_sub_selection(); dispatch(&mut app.scene, EditorAction::Redo) }
        "shade_smooth" => {
            let ids = app.scene.all_selected_ids();
            if ids.is_empty() { Err("No object selected".into()) }
            else {
                for o in &mut app.scene.objects { if ids.contains(&o.id) { o.smooth_shaded = true; } }
                Ok(format!("Shade Smooth ({})", ids.len()))
            }
        }
        "shade_flat" => {
            let ids = app.scene.all_selected_ids();
            if ids.is_empty() { Err("No object selected".into()) }
            else {
                for o in &mut app.scene.objects { if ids.contains(&o.id) { o.smooth_shaded = false; } }
                Ok(format!("Shade Flat ({})", ids.len()))
            }
        }
        "toggle_shade" => {
            let ids = app.scene.all_selected_ids();
            if ids.is_empty() { Err("No object selected".into()) }
            else {
                let target_smooth = app.scene.selected().map(|o| !o.smooth_shaded).unwrap_or(true);
                for o in &mut app.scene.objects { if ids.contains(&o.id) { o.smooth_shaded = target_smooth; } }
                Ok(if target_smooth { "Shade Smooth".into() } else { "Shade Flat".into() })
            }
        }
        "duplicate" => {
            let ids = app.scene.all_selected_ids();
            if ids.is_empty() { Err("No object selected".into()) }
            else {
                app.scene.push_undo("Duplicate");
                let copies: Vec<_> = app.scene.objects.iter().filter(|o| ids.contains(&o.id)).cloned().collect();
                let mut new_ids = Vec::new();
                for orig in copies {
                    let mut copy = orig.clone();
                    copy.id = app.scene.next_id;
                    app.scene.next_id += 1;
                    copy.name = format!("{}_Copy", orig.name);
                    copy.transform.position.x += 1.8;
                    new_ids.push(copy.id);
                    app.scene.objects.push(copy);
                }
                app.scene.selected_ids.clear();
                for &nid in &new_ids { app.scene.selected_ids.insert(nid); }
                app.scene.selected_id = new_ids.last().copied();
                app.clear_sub_selection();
                Ok(format!("Duplicated {} obj", new_ids.len()))
            }
        }
        "join_all" => {
            let sel_ids = app.scene.all_selected_ids();
            if sel_ids.len() >= 2 {
                app.scene.push_undo("Join Selected (Ctrl+J)");
                let to_join: Vec<_> = app.scene.objects.iter().filter(|o| sel_ids.contains(&o.id)).cloned().collect();
                let mut acc = app.scene.object_world_mesh(&to_join[0], None);
                for o in &to_join[1..] {
                    acc = poly_ops::merge(&acc, &app.scene.object_world_mesh(o, None));
                }
                app.scene.objects.retain(|o| !sel_ids.contains(&o.id));
                app.scene.add_object("Joined_Mesh", acc);
                app.clear_sub_selection();
                Ok(format!("Joined {} Selected", to_join.len()))
            } else if app.scene.objects.len() < 2 {
                Err("Need 2+ objects to Join".into())
            } else {
                app.scene.push_undo("Join All (Ctrl+J)");
                let mut acc = app.scene.object_world_mesh(&app.scene.objects[0], None);
                for o in &app.scene.objects[1..] {
                    acc = poly_ops::merge(&acc, &app.scene.object_world_mesh(o, None));
                }
                app.scene.objects.clear();
                app.scene.add_object("Joined_Mesh", acc);
                app.clear_sub_selection();
                Ok("Joined All Objects".into())
            }
        }
        "center_origin" => {
            app.scene.push_undo("Origin to Geometry");
            if let Some(o) = app.scene.selected_mut() {
                poly_ops::center_origin(&mut o.mesh);
                o.transform.position = Vec3::ZERO;
                Ok("Centered Origin".into())
            } else { Err("No object selected".into()) }
        }
        "drop_to_floor" => {
            app.scene.push_undo("Drop to Floor");
            if let Some(o) = app.scene.selected_mut() {
                poly_ops::drop_to_floor(&mut o.mesh);
                o.transform.position.y = 0.0;
                Ok("Dropped to Floor".into())
            } else { Err("No object selected".into()) }
        }
        "delete_obj" => {
            let ids = app.scene.all_selected_ids();
            if !ids.is_empty() {
                app.scene.push_undo("Delete Selected");
                app.scene.objects.retain(|o| !ids.contains(&o.id));
                app.scene.selected_ids.clear();
                app.scene.selected_id = app.scene.objects.last().map(|o| o.id);
                if let Some(id) = app.scene.selected_id { app.scene.selected_ids.insert(id); }
                app.clear_sub_selection();
                Ok(format!("Deleted {} obj", ids.len()))
            } else { Err("No object selected".into()) }
        }
        "obj_select_all" => {
            app.scene.select_all_objects();
            let n = app.scene.selected_ids.len();
            app.clear_sub_selection();
            Ok(format!("Selected All ({})", n))
        }
        "obj_select_none" => {
            app.scene.clear_selection();
            app.clear_sub_selection();
            Ok("Cleared Selection".into())
        }

        // Targeted Blender Edit Mode Ops
        "extrude" => {
            let faces = app.active_edit_faces();
            if faces.is_empty() { Err("No object selected".into()) }
            else {
                app.scene.push_undo("Extrude Faces");
                let sel_count = app.selected_faces.len();
                let target = if sel_count > 0 { faces } else {
                    if let Some(o) = app.scene.selected() {
                        let best = (0..o.mesh.faces.len())
                            .max_by(|&a, &b| o.mesh.face_center(a).y.partial_cmp(&o.mesh.face_center(b).y).unwrap_or(std::cmp::Ordering::Equal))
                            .unwrap_or(0);
                        vec![best]
                    } else { vec![] }
                };
                if let Some(o) = app.scene.selected_mut() {
                    poly_ops::extrude_faces(&mut o.mesh, &target, 0.55);
                    Ok(format!("Extruded {} face(s)", target.len()))
                } else { Err("No object selected".into()) }
            }
        }
        "inset" => {
            let faces = app.active_edit_faces();
            if faces.is_empty() { Err("No object selected".into()) }
            else {
                app.scene.push_undo("Inset Faces");
                if let Some(o) = app.scene.selected_mut() {
                    poly_ops::inset_faces(&mut o.mesh, &faces, 0.28);
                    Ok(format!("Inset {} face(s)", faces.len()))
                } else { Err("No object selected".into()) }
            }
        }
        "bevel" => {
            let faces = app.active_edit_faces();
            if faces.is_empty() { Err("No object selected".into()) }
            else {
                app.scene.push_undo("Bevel Faces");
                if let Some(o) = app.scene.selected_mut() {
                    poly_ops::bevel_faces(&mut o.mesh, &faces, 0.22);
                    Ok(format!("Beveled {} face(s)", faces.len()))
                } else { Err("No object selected".into()) }
            }
        }
        "loop_cut" => {
            app.scene.push_undo("Loop Cut (Ctrl+R)");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                o.mesh = poly_ops::loop_cut_subdivide_edges(&o.mesh);
                Ok(format!("Loop Cut -> {} faces", o.mesh.faces.len()))
            } else { Err("No object selected".into()) }
        }
        "subdivide" | "mod_subsurf" => {
            app.clear_sub_selection();
            let r = dispatch(&mut app.scene, EditorAction::Subdivide(1));
            if let Some(o) = app.scene.selected_mut() { o.smooth_shaded = true; }
            r
        }
        "poke" => {
            app.scene.push_undo("Poke Faces");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                poly_ops::poke_faces(&mut o.mesh, 0.14);
                Ok("Poked Faces".into())
            } else { Err("No object selected".into()) }
        }
        "triangulate" => {
            app.scene.push_undo("Triangulate");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                poly_ops::triangulate_mesh(&mut o.mesh);
                Ok(format!("Triangulated ({} tris)", o.mesh.faces.len()))
            } else { Err("No object selected".into()) }
        }
        "smooth" => dispatch(&mut app.scene, EditorAction::Smooth(2)),
        "deform_twist" => {
            app.scene.push_undo("Twist Deform");
            if let Some(o) = app.scene.selected_mut() {
                if o.mesh.vertices.len() < 32 { o.mesh = poly_ops::loop_cut_subdivide_edges(&o.mesh); }
                poly_ops::deform_twist(&mut o.mesh, 45.0);
                Ok("Twisted 45°".into())
            } else { Err("No object selected".into()) }
        }
        "deform_taper" => {
            app.scene.push_undo("Taper Deform");
            if let Some(o) = app.scene.selected_mut() {
                poly_ops::deform_taper(&mut o.mesh, -0.45);
                Ok("Tapered Mesh".into())
            } else { Err("No object selected".into()) }
        }
        "deform_bend" => {
            app.scene.push_undo("Bend Deform");
            if let Some(o) = app.scene.selected_mut() {
                if o.mesh.vertices.len() < 32 { o.mesh = poly_ops::loop_cut_subdivide_edges(&o.mesh); }
                poly_ops::deform_bend(&mut o.mesh, 35.0);
                Ok("Bent 35°".into())
            } else { Err("No object selected".into()) }
        }
        "flip_normals" => {
            app.scene.push_undo("Flip Normals");
            if let Some(o) = app.scene.selected_mut() {
                poly_ops::flip_normals(&mut o.mesh);
                Ok("Flipped Normals".into())
            } else { Err("No object selected".into()) }
        }

        // Blender Modifiers
        "mod_mirror_x" | "mirror_x" => { app.clear_sub_selection(); dispatch(&mut app.scene, EditorAction::MirrorX) }
        "mod_mirror_y" => {
            app.scene.push_undo("Mirror Y");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() { o.mesh = poly_ops::mirror_merge(&o.mesh, Axis::Y); Ok("Mirrored Y".into()) }
            else { Err("No object selected".into()) }
        }
        "mod_mirror_z" => {
            app.scene.push_undo("Mirror Z");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() { o.mesh = poly_ops::mirror_merge(&o.mesh, Axis::Z); Ok("Mirrored Z".into()) }
            else { Err("No object selected".into()) }
        }
        "mod_solidify" => {
            app.scene.push_undo("Solidify Modifier");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                o.mesh = poly_ops::solidify(&o.mesh, 0.14);
                Ok("Applied Solidify".into())
            } else { Err("No object selected".into()) }
        }
        "mod_array_linear" => {
            app.scene.push_undo("Array Linear 3x");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                o.mesh = cad::apply_modifiers(&o.mesh, &[Modifier::ArrayLinear { count: 3, offset: Vec3::new(1.9, 0.0, 0.0) }]);
                Ok("Applied Linear Array (3x)".into())
            } else { Err("No object selected".into()) }
        }
        "mod_array_radial" => {
            app.scene.push_undo("Array Radial 6x");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                o.mesh = cad::apply_modifiers(&o.mesh, &[Modifier::ArrayRadial { count: 6, radius: 1.8 }]);
                Ok("Applied Radial Array (6x)".into())
            } else { Err("No object selected".into()) }
        }
        "cad_union" => { app.clear_sub_selection(); dispatch(&mut app.scene, EditorAction::BooleanSelectedWithLast(BooleanOp::Union)) }
        "cad_subtract" => { app.clear_sub_selection(); dispatch(&mut app.scene, EditorAction::BooleanSelectedWithLast(BooleanOp::Subtract)) }
        "cad_intersect" => { app.clear_sub_selection(); dispatch(&mut app.scene, EditorAction::BooleanSelectedWithLast(BooleanOp::Intersect)) }

        // Paint Swatches & Pure-Rust Edit-Mode / Paint-Mode Painting Tools (v6.1.0)
        "paint_white" | "paint_silver" | "paint_charcoal" | "paint_red" | "paint_teal" | "paint_gold" => {
            let (col, name) = match id {
                "paint_white" => (Color::rgb(0.95, 0.96, 0.98), "White"),
                "paint_silver" => (Color::rgb(0.68, 0.71, 0.76), "Silver"),
                "paint_charcoal" => (Color::rgb(0.22, 0.24, 0.28), "Charcoal"),
                "paint_red" => (Color::rgb(0.90, 0.28, 0.30), "Crimson"),
                "paint_teal" => (Color::rgb(0.20, 0.76, 0.72), "Teal"),
                _ => (Color::rgb(0.94, 0.76, 0.26), "Gold"),
            };
            app.paint_color = col;
            if !app.active_tool.starts_with("edit_paint_") {
                app.active_tool = "edit_paint_brush".into();
            }
            Ok(format!("Paint Color: {}", name))
        }
        "edit_paint_color" => {
            const PALETTE: &[(&str, Color)] = &[
                ("Crimson",  Color { r: 0.92, g: 0.24, b: 0.28, a: 1.0 }),
                ("Coral",    Color { r: 0.96, g: 0.48, b: 0.24, a: 1.0 }),
                ("Gold",     Color { r: 0.95, g: 0.78, b: 0.22, a: 1.0 }),
                ("Emerald",  Color { r: 0.22, g: 0.78, b: 0.44, a: 1.0 }),
                ("Teal",     Color { r: 0.18, g: 0.76, b: 0.74, a: 1.0 }),
                ("Sky Blue", Color { r: 0.24, g: 0.62, b: 0.96, a: 1.0 }),
                ("Cobalt",   Color { r: 0.26, g: 0.36, b: 0.88, a: 1.0 }),
                ("Violet",   Color { r: 0.68, g: 0.34, b: 0.92, a: 1.0 }),
                ("White",    Color { r: 0.96, g: 0.97, b: 0.99, a: 1.0 }),
                ("Charcoal", Color { r: 0.20, g: 0.22, b: 0.26, a: 1.0 }),
            ];
            let cur = app.paint_color;
            let best_i = PALETTE
                .iter()
                .enumerate()
                .min_by(|(_, (_, a)), (_, (_, b))| {
                    let da = (a.r - cur.r).powi(2) + (a.g - cur.g).powi(2) + (a.b - cur.b).powi(2);
                    let db = (b.r - cur.r).powi(2) + (b.g - cur.g).powi(2) + (b.b - cur.b).powi(2);
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            let next_i = (best_i + 1) % PALETTE.len();
            app.paint_color = PALETTE[next_i].1;
            Ok(format!("Paint Color: {}", PALETTE[next_i].0))
        }
        "edit_paint_bucket" => {
            app.active_tool = "edit_paint_bucket".into();
            if app.workspace_mode == "edit" && !app.selected_faces.is_empty() {
                let faces: Vec<usize> = app.selected_faces.iter().copied().collect();
                let c = app.paint_color;
                app.scene.push_undo("Bucket Paint Selected Faces");
                if let Some(o) = app.scene.selected_mut() {
                    let n = material::paint_faces(&mut o.mesh, &faces, c, 1.0, true);
                    Ok(format!("Bucket painted {} selected face(s) (tap any face to flood-fill)", n))
                } else {
                    Ok("Bucket Paint active (tap any face to flood-fill)".into())
                }
            } else {
                Ok("Bucket Paint active (tap any face to flood-fill)".into())
            }
        }
        "edit_paint_brush" => {
            app.active_tool = "edit_paint_brush".into();
            Ok(format!("Paint Brush (size {:.2}) — drag on mesh", app.brush_radius))
        }
        "edit_paint_smudge" => {
            app.active_tool = "edit_paint_smudge".into();
            Ok(format!("Smudge Brush (size {:.2}) — drag to blend colors", app.brush_radius))
        }
        "edit_paint_erase" => {
            app.active_tool = "edit_paint_erase".into();
            if app.workspace_mode == "edit" && !app.selected_faces.is_empty() {
                let faces: Vec<usize> = app.selected_faces.iter().copied().collect();
                app.scene.push_undo("Erase Selected Face Paint");
                if let Some(o) = app.scene.selected_mut() {
                    let n = material::paint_erase_faces(&mut o.mesh, &faces);
                    Ok(format!("Erased paint on {} face(s) (drag to erase)", n))
                } else {
                    Ok("Paint Eraser active (drag on mesh)".into())
                }
            } else {
                Ok("Paint Eraser active (drag on mesh)".into())
            }
        }
        "edit_paint_eyedrop" => {
            app.active_tool = "edit_paint_eyedrop".into();
            Ok("Eyedropper active (tap any face to pick color)".into())
        }
        "edit_paint_grad" => {
            let c_top = app.paint_color;
            let c_bot = Color::rgb(c_top.r * 0.28, c_top.g * 0.28, c_top.b * 0.32);
            let faces: Vec<usize> = if app.workspace_mode == "edit" {
                app.selected_faces.iter().copied().collect()
            } else {
                Vec::new()
            };
            app.scene.push_undo("Gradient Paint");
            if let Some(o) = app.scene.selected_mut() {
                let f_opt = if faces.is_empty() { None } else { Some(faces.as_slice()) };
                let n = material::paint_gradient_mesh(&mut o.mesh, c_bot, c_top, 1, f_opt);
                Ok(format!("Applied vertical gradient ({} verts)", n))
            } else {
                Err("No object selected".into())
            }
        }
        "paint_fill" => { let c = app.paint_color; dispatch(&mut app.scene, EditorAction::SetMaterialColor(c)) }

        // Bone Making, Armature & Skinning (v2.5.0)
        "bone_select" => { app.active_tool = "bone_select".into(); Ok("Bone Select (Tap Bone)".into()) }
        "bone_place" => { app.active_tool = "bone_place".into(); Ok("Place Bone (Tap Viewport)".into()) }
        "bone_add" => {
            if app.scene.selected().map(|o| !o.is_renderable_mesh()).unwrap_or(true) {
                if let Some(mid) = app.scene.objects.iter().find(|o| o.visible && o.is_renderable_mesh()).map(|o| o.id) {
                    app.scene.select_single(mid);
                }
            }
            app.scene.push_undo("Add Bone");
            let cur_b = app.selected_bone;
            let mut next_b = None;
            let out = if let Some(o) = app.scene.selected_mut() {
                let idx = if o.skeleton.bones.is_empty() {
                    let b = o.mesh.bounds();
                    let c = b.center();
                    let h = (b.max.y - b.min.y).max(1.2);
                    o.skeleton.add_bone("Root", None, Vec3::new(c.x, b.min.y, c.z), Vec3::new(c.x, b.min.y + h * 0.55, c.z))
                } else {
                    let last = cur_b.unwrap_or(o.skeleton.bones.len() - 1).min(o.skeleton.bones.len() - 1);
                    o.skeleton.extrude_bone(last, Vec3::ZERO).unwrap_or(0)
                };
                o.skeleton.auto_weight_mesh(&mut o.mesh);
                next_b = Some(idx);
                Ok(format!("Added Bone ({} total)", o.skeleton.bones.len()))
            } else { Err("No object selected".into()) };
            if next_b.is_some() { app.selected_bone = next_b; }
            out
        }
        "bone_extrude" => {
            if app.scene.selected().map(|o| !o.is_renderable_mesh()).unwrap_or(true) {
                if let Some(mid) = app.scene.objects.iter().find(|o| o.visible && o.is_renderable_mesh()).map(|o| o.id) {
                    app.scene.select_single(mid);
                }
            }
            app.scene.push_undo("Extrude Bone");
            let cur_b = app.selected_bone;
            let mut next_b = None;
            let out = if let Some(o) = app.scene.selected_mut() {
                if o.skeleton.bones.is_empty() {
                    let b = o.mesh.bounds();
                    let c = b.center();
                    let idx = o.skeleton.add_bone("Root", None, Vec3::new(c.x, b.min.y, c.z), Vec3::new(c.x, c.y + 0.5, c.z));
                    o.skeleton.auto_weight_mesh(&mut o.mesh);
                    next_b = Some(idx);
                    Ok("Created Root Bone".into())
                } else {
                    let p = cur_b.unwrap_or(o.skeleton.bones.len() - 1).min(o.skeleton.bones.len() - 1);
                    if let Some(idx) = o.skeleton.extrude_bone(p, Vec3::ZERO) {
                        o.skeleton.auto_weight_mesh(&mut o.mesh);
                        next_b = Some(idx);
                        Ok(format!("Extruded {} ({} bones)", o.skeleton.bones[idx].name, o.skeleton.bones.len()))
                    } else { Err("Extrude failed".into()) }
                }
            } else { Err("No object selected".into()) };
            if next_b.is_some() { app.selected_bone = next_b; }
            out
        }
        "bone_subdiv" => {
            app.scene.push_undo("Subdivide Bone");
            let cur_b = app.selected_bone;
            let mut next_b = None;
            let out = if let Some(o) = app.scene.selected_mut() {
                if o.skeleton.bones.is_empty() { Err("No bones to subdivide".into()) }
                else {
                    let bi = cur_b.unwrap_or(0).min(o.skeleton.bones.len() - 1);
                    if let Some(ni) = o.skeleton.subdivide_bone(bi) {
                        o.skeleton.auto_weight_mesh(&mut o.mesh);
                        next_b = Some(ni);
                        Ok(format!("Subdivided Bone ({} total)", o.skeleton.bones.len()))
                    } else { Err("Subdivide failed".into()) }
                }
            } else { Err("No object selected".into()) };
            if next_b.is_some() { app.selected_bone = next_b; }
            out
        }
        "bone_mirror" => {
            app.scene.push_undo("Mirror Bone X");
            let cur_b = app.selected_bone;
            let mut next_b = None;
            let out = if let Some(o) = app.scene.selected_mut() {
                if o.skeleton.bones.is_empty() { Err("No bone to mirror".into()) }
                else {
                    let bi = cur_b.unwrap_or(0).min(o.skeleton.bones.len() - 1);
                    if let Some(ni) = o.skeleton.mirror_x_bone(bi) {
                        o.skeleton.auto_weight_mesh(&mut o.mesh);
                        next_b = Some(ni);
                        Ok(format!("Mirrored -> {}", o.skeleton.bones[ni].name))
                    } else { Err("Mirror failed".into()) }
                }
            } else { Err("No object selected".into()) };
            if next_b.is_some() { app.selected_bone = next_b; }
            out
        }
        "bone_bind" => {
            if let Some(o) = app.scene.selected_mut() {
                if o.skeleton.bones.is_empty() { Err("Add bones before binding".into()) }
                else {
                    o.skeleton.auto_weight_mesh(&mut o.mesh);
                    Ok(format!("Bound {} verts to {} bones", o.mesh.vertices.len(), o.skeleton.bones.len()))
                }
            } else { Err("No object selected".into()) }
        }
        "bone_humanoid" => {
            app.scene.push_undo("Humanoid Rig");
            let mut set_zero = false;
            let out = if let Some(o) = app.scene.selected_mut() {
                let b = o.mesh.bounds();
                o.skeleton = forgemesh_core::rig::Skeleton::build_humanoid_for_bounds(b.min, b.max);
                o.skeleton.auto_weight_mesh(&mut o.mesh);
                set_zero = true;
                Ok(format!("Built Humanoid Rig ({} bones)", o.skeleton.bones.len()))
            } else { Err("No object selected".into()) };
            if set_zero { app.selected_bone = Some(0); }
            out
        }
        "bone_reset_pose" => {
            if let Some(o) = app.scene.selected_mut() {
                o.skeleton.reset_pose();
                Ok("Reset Bone Pose".into())
            } else { Err("No object selected".into()) }
        }
        "bone_delete" => {
            app.scene.push_undo("Delete Bone");
            let cur_b = app.selected_bone;
            let mut next_b: Option<Option<usize>> = None;
            let out = if let Some(o) = app.scene.selected_mut() {
                if o.skeleton.bones.is_empty() { Err("No bone to delete".into()) }
                else {
                    let bi = cur_b.unwrap_or(o.skeleton.bones.len() - 1).min(o.skeleton.bones.len() - 1);
                    o.skeleton.delete_bone(bi);
                    o.skeleton.auto_weight_mesh(&mut o.mesh);
                    next_b = Some(if o.skeleton.bones.is_empty() { None } else { Some(bi.saturating_sub(1)) });
                    Ok(format!("Deleted Bone ({} left)", o.skeleton.bones.len()))
                }
            } else { Err("No object selected".into()) };
            if let Some(nb) = next_b { app.selected_bone = nb; }
            out
        }
        "rig_auto" => {
            let r = dispatch(&mut app.scene, EditorAction::AddAutoRig);
            let _ = dispatch(&mut app.scene, EditorAction::SetPoseKeyframe { time_sec: 0.0, bone_idx: 1, rot_deg: Vec3::ZERO });
            let _ = dispatch(&mut app.scene, EditorAction::SetPoseKeyframe { time_sec: 1.0, bone_idx: 1, rot_deg: Vec3::new(0.0, 0.0, 32.0) });
            let _ = dispatch(&mut app.scene, EditorAction::SetPoseKeyframe { time_sec: 2.0, bone_idx: 1, rot_deg: Vec3::ZERO });
            app.selected_bone = Some(0);
            r
        }
        "rig_play" => {
            app.anim_playing = !app.anim_playing;
            Ok(if app.anim_playing { "Playing Animation".into() } else { "Paused Animation".into() })
        }

        // Movable Camera Object & POV Controls
        "add_camera" => {
            app.scene.push_undo("Add Camera");
            let eye = app.camera.eye();
            let target = app.camera.target;
            let fov = app.camera.fov_deg;
            let cid = app.scene.add_camera("Camera", eye, Some(target), fov);
            Ok(format!("Added Camera (id={})", cid))
        }
        "cam_pov" => {
            if app.scene.active_camera_object().is_none() {
                let eye = app.camera.eye();
                let target = app.camera.target;
                let fov = app.camera.fov_deg;
                app.scene.add_camera("Camera", eye, Some(target), fov);
            }
            app.camera_pov_mode = !app.camera_pov_mode;
            Ok(if app.camera_pov_mode { "Camera POV: ON".into() } else { "Camera POV: OFF (Viewport)".into() })
        }
        "cam_align_view" => {
            app.scene.push_undo("Align Camera to View");
            let eye = app.camera.eye();
            let target = app.camera.target;
            let fov = app.camera.fov_deg;
            let cid = match app.scene.active_camera_object() {
                Some(c) => c.id,
                None => app.scene.add_camera("Camera", eye, Some(target), fov),
            };
            if let Some(cam) = app.scene.objects.iter_mut().find(|o| o.id == cid) {
                cam.transform.position = eye;
                cam.transform.rotation_deg = look_at_euler_deg(eye, target);
                cam.camera_fov_deg = fov;
            }
            app.scene.select_single(cid);
            app.auto_key_selected_if_enabled();
            Ok("Aligned Active Camera to View".into())
        }

        // Studio Lighting Controls (Real Movable & Animatable Light Objects)
        "add_light_sun" => {
            app.scene.push_undo("Add Sun Light");
            let id = app.scene.add_light_object("Sun", LightKind::Sun, Vec3::new(3.0, 5.0, 2.5), Color::rgb(1.0, 0.96, 0.90), 2.6);
            Ok(format!("Added Sun Light (id={})", id))
        }
        "add_light_point" => {
            app.scene.push_undo("Add Point Light");
            let idx = app.scene.lighting.lights.len();
            let pos = Vec3::new(2.2 - (idx as f32) * 1.1, 2.4, 2.2);
            let id = app.scene.add_light_object("Point", LightKind::Point, pos, Color::rgb(1.0, 0.88, 0.74), 2.2);
            Ok(format!("Added Point Light (id={})", id))
        }
        "add_light_spot" => {
            app.scene.push_undo("Add Spot Light");
            let id = app.scene.add_light_object("Spot", LightKind::Spot, Vec3::new(-2.4, 3.8, 2.4), Color::rgb(0.85, 0.93, 1.0), 2.4);
            Ok(format!("Added Spot Light (id={})", id))
        }
        "add_light_area" => {
            app.scene.push_undo("Add Area Light");
            let id = app.scene.add_light_object("Area", LightKind::Area, Vec3::new(0.0, 4.2, 1.8), Color::rgb(0.96, 0.98, 1.0), 2.0);
            Ok(format!("Added Area Light (id={})", id))
        }
        "light_env_studio" => { app.scene.lighting.env_preset = 0; Ok("HDRI: Studio".into()) }
        "light_env_sunset" => { app.scene.lighting.env_preset = 1; Ok("HDRI: Sunset".into()) }
        "light_env_night" => { app.scene.lighting.env_preset = 2; Ok("HDRI: Night".into()) }
        "light_env_clay" => { app.scene.lighting.env_preset = 3; Ok("HDRI: Clay".into()) }
        "light_env_cycle" => {
            app.scene.lighting.env_preset = (app.scene.lighting.env_preset + 1) % 4;
            Ok(format!("HDRI: {}", app.scene.lighting.env_name()))
        }
        "light_exp_up" => {
            app.scene.lighting.exposure = (app.scene.lighting.exposure + 0.15).min(2.8);
            Ok(format!("Exposure: {:.2}", app.scene.lighting.exposure))
        }
        "light_exp_down" => {
            app.scene.lighting.exposure = (app.scene.lighting.exposure - 0.15).max(0.35);
            Ok(format!("Exposure: {:.2}", app.scene.lighting.exposure))
        }
        "light_ibl_up" => {
            app.scene.lighting.ibl_strength = (app.scene.lighting.ibl_strength + 0.15).min(2.5);
            Ok(format!("IBL: {:.2}", app.scene.lighting.ibl_strength))
        }
        "light_ibl_down" => {
            app.scene.lighting.ibl_strength = (app.scene.lighting.ibl_strength - 0.15).max(0.0);
            Ok(format!("IBL: {:.2}", app.scene.lighting.ibl_strength))
        }
        "light_ao_toggle" => {
            app.scene.lighting.ao_strength = if app.scene.lighting.ao_strength > 0.1 { 0.0 } else { 0.86 };
            Ok(if app.scene.lighting.ao_strength > 0.1 { "Contact AO: ON".into() } else { "Contact AO: OFF".into() })
        }
        "light_sun_rot" => {
            app.scene.lighting.sun_azimuth_deg = (app.scene.lighting.sun_azimuth_deg + 45.0) % 360.0;
            Ok(format!("Sun Azimuth: {:.0}°", app.scene.lighting.sun_azimuth_deg))
        }
        "light_reset" => {
            app.scene.push_undo("Reset Studio Lights");
            let prev_sel = app.scene.selected_id;
            app.scene.objects.retain(|o| !matches!(o.kind, ObjectKind::Light(_)));
            app.scene.lighting = SceneLighting::default();
            app.scene.add_light_object("Key Sun", LightKind::Sun, Vec3::new(3.2, 4.6, 3.0), Color::rgb(1.0, 0.96, 0.91), 2.85);
            app.scene.add_light_object("Fill Point", LightKind::Point, Vec3::new(-4.2, 2.4, -2.5), Color::rgb(0.76, 0.86, 1.0), 1.35);
            app.scene.add_light_object("Rim Spot", LightKind::Spot, Vec3::new(-1.2, 3.2, -4.5), Color::rgb(0.88, 0.94, 1.0), 1.45);
            if let Some(ps) = prev_sel {
                if app.scene.objects.iter().any(|o| o.id == ps) {
                    app.scene.select_single(ps);
                }
            }
            app.scene.sync_lights_from_objects();
            Ok("Reset 3-Point Studio Rig".into())
        }

        // Studio Render Settings & Output
        "render_res_cycle" => {
            app.scene.render_settings.res_preset = (app.scene.render_settings.res_preset + 1) % 3;
            Ok(format!("Render Res: {}", app.scene.render_settings.res_label()))
        }
        "render_bg_toggle" => {
            app.scene.render_settings.transparent_bg = !app.scene.render_settings.transparent_bg;
            Ok(if app.scene.render_settings.transparent_bg { "Render BG: Transparent PNG".into() } else { "Render BG: Studio HDRI".into() })
        }
        "render_clay_toggle" => {
            app.scene.render_settings.clay_pass = !app.scene.render_settings.clay_pass;
            Ok(if app.scene.render_settings.clay_pass { "Clay Pass: ON".into() } else { "Clay Pass: OFF".into() })
        }
        "render_wire_toggle" => {
            app.scene.render_settings.wireframe_pass = !app.scene.render_settings.wireframe_pass;
            Ok(if app.scene.render_settings.wireframe_pass { "Wire Pass: ON".into() } else { "Wire Pass: OFF".into() })
        }
        "render_grid_toggle" => {
            app.scene.render_settings.show_grid = !app.scene.render_settings.show_grid;
            Ok(if app.scene.render_settings.show_grid { "Floor Grid: ON".into() } else { "Floor Grid: OFF".into() })
        }

        // Studio Render & Animated Film Exports
        "render_snap" => {
            let rs = app.scene.render_settings.clone();
            let (w, h) = rs.dimensions();
            let opts = RenderOptions {
                wireframe: rs.wireframe_pass,
                clay_matcap: rs.clay_pass,
                show_grid: rs.show_grid,
                transparent_bg: rs.transparent_bg,
                ..RenderOptions::default()
            };
            app.scene.sync_lights_from_objects();
            let fb = render::render_scene_active_camera(&app.scene, app.camera, w, h, opts);
            app.last_export_buf = render::encode_png(&fb);
            let cam_lbl = app.scene.active_camera_object().map(|c| c.name.as_str()).unwrap_or("Viewport");
            Ok(format!("Rendered {} via {} ({} KB)", rs.res_label(), cam_lbl, app.last_export_buf.len().max(1024) / 1024))
        }
        "render_quad" => {
            let fb = render::render_quad_view(&app.scene, 360, 270);
            app.last_export_buf = render::encode_png(&fb);
            Ok(format!("4-View Sheet ({} KB)", app.last_export_buf.len() / 1024))
        }
        "export_glb" => {
            app.last_export_buf = io::export_glb(&app.scene);
            let tracks = app.scene.objects.iter().filter(|o| !o.anim_track.keyframes.is_empty()).count();
            Ok(format!("Exported GLB ({} KB, {} anim)", app.last_export_buf.len().max(1024) / 1024, tracks))
        }
        "export_fbx" => {
            app.last_export_buf = io::export_fbx_ascii(&app.scene).into_bytes();
            let tracks = app.scene.objects.iter().filter(|o| !o.anim_track.keyframes.is_empty()).count();
            Ok(format!("Exported FBX 7.4 ({} KB, {} anim)", app.last_export_buf.len().max(1024) / 1024, tracks))
        }
        "export_usda" => {
            app.last_export_buf = io::export_usda(&app.scene).into_bytes();
            let tracks = app.scene.objects.iter().filter(|o| !o.anim_track.keyframes.is_empty()).count();
            Ok(format!("Exported USD ({} KB, {} anim)", app.last_export_buf.len().max(1024) / 1024, tracks))
        }
        "export_stl" => { app.last_export_buf = io::export_stl_binary(&app.scene); Ok(format!("Exported STL ({} KB)", app.last_export_buf.len().max(1024) / 1024)) }
        "save_project" => { app.last_export_buf = forgemesh_core::project::save_project_json(&app.scene).into_bytes(); Ok(format!("Saved Project ({} KB)", app.last_export_buf.len().max(1024) / 1024)) }
        "export_obj" => { app.last_export_buf = io::export_obj(&app.scene, None).into_bytes(); Ok(format!("Exported OBJ ({} KB)", app.last_export_buf.len().max(1024) / 1024)) }
        "mode_uv" => {
            app.workspace_mode = "uv".into();
            app.active_tool = "uv_smart".into();
            app.clear_sub_selection();
            app.scene.mode = EditMode::Uv;
            Ok("UV / Retopo Mode".into())
        }

        // UV Editing Actions (v2.7.0)
        "uv_smart" => {
            app.scene.push_undo("Smart UV Unwrap");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh.uv_unwrap_smart_box();
                Ok("Smart Box UV Unwrapped".into())
            } else { Err("No object selected".into()) }
        }
        "uv_planar" => {
            app.scene.push_undo("Planar UV Project");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh.uv_unwrap_planar(2);
                Ok("Planar UV Projected".into())
            } else { Err("No object selected".into()) }
        }
        "uv_cyl" => {
            app.scene.push_undo("Cylindrical UV");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh.uv_unwrap_cylindrical();
                Ok("Cylindrical UV Unwrapped".into())
            } else { Err("No object selected".into()) }
        }
        "uv_sphere" => {
            app.scene.push_undo("Spherical UV");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh.uv_unwrap_spherical();
                Ok("Spherical UV Unwrapped".into())
            } else { Err("No object selected".into()) }
        }
        "uv_rot_90" => {
            app.scene.push_undo("Rotate UV 90");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh.uv_transform(0.0, 0.0, 90.0, 1.0);
                Ok("Rotated UVs 90°".into())
            } else { Err("No object selected".into()) }
        }
        "uv_flip_u" => {
            app.scene.push_undo("Flip U");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh.uv_flip(true, false);
                Ok("Flipped UVs (U)".into())
            } else { Err("No object selected".into()) }
        }
        "uv_pack" => {
            app.scene.push_undo("Pack UVs");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh.uv_pack_normalize();
                Ok("Packed UVs into [0..1]".into())
            } else { Err("No object selected".into()) }
        }
        "uv_checker" => {
            app.uv_checker = !app.uv_checker;
            Ok(if app.uv_checker { "UV Checker: ON".into() } else { "UV Checker: OFF".into() })
        }

        // Retopology Engine Actions (v2.7.0)
        "retopo_decimate" => {
            app.scene.push_undo("Decimate 50%");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                let before = o.mesh.faces.len();
                o.mesh = poly_ops::retopo_decimate(&o.mesh, 0.50);
                Ok(format!("Decimated {} -> {}f", before, o.mesh.faces.len()))
            } else { Err("No object selected".into()) }
        }
        "retopo_quad" => {
            app.scene.push_undo("Tris to Quads");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                let before = o.mesh.faces.len();
                o.mesh = poly_ops::retopo_tris_to_quads(&o.mesh);
                Ok(format!("Tris->Quads: {} -> {}f", before, o.mesh.faces.len()))
            } else { Err("No object selected".into()) }
        }
        "retopo_remesh" => {
            app.scene.push_undo("Quad Remesh");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                o.mesh = poly_ops::retopo_quad_remesh(&o.mesh);
                o.smooth_shaded = true;
                Ok(format!("Quad Remesh ({}f)", o.mesh.faces.len()))
            } else { Err("No object selected".into()) }
        }
        "retopo_relax" => {
            app.scene.push_undo("Relax Topology");
            if let Some(o) = app.scene.selected_mut() {
                o.mesh = poly_ops::retopo_relax(&o.mesh, 3);
                Ok("Relaxed Edge Flow".into())
            } else { Err("No object selected".into()) }
        }
        "retopo_weld" => {
            app.scene.push_undo("Weld Doubles");
            app.clear_sub_selection();
            if let Some(o) = app.scene.selected_mut() {
                let before = o.mesh.vertices.len();
                o.mesh = poly_ops::retopo_merge_by_distance(&o.mesh, 0.015);
                Ok(format!("Welded {} -> {}v", before, o.mesh.vertices.len()))
            } else { Err("No object selected".into()) }
        }
        "knife" => {
            if app.active_tool == "knife" && app.knife_strokes.is_empty() {
                app.active_tool = "select".into();
                app.reset_knife_state();
                Ok("Knife cancelled".into())
            } else {
                app.active_tool = "knife".into();
                app.reset_knife_state();
                Ok("Knife: Slide & release points, then tap Cut ✓".into())
            }
        }
        "knife_new" => {
            app.knife_chain_open = false;
            app.knife_hover_pt = None;
            app.knife_hover_edge = None;
            app.knife_hover_snapped = false;
            Ok("New cut chain — tap/slide next cut".into())
        }
        "knife_mid" => {
            app.knife_mid_snap = !app.knife_mid_snap;
            Ok(if app.knife_mid_snap { "Knife Midpoint Snap: ON".into() } else { "Knife Midpoint Snap: OFF".into() })
        }
        "knife_thru" => {
            app.knife_cut_through = !app.knife_cut_through;
            Ok(if app.knife_cut_through { "Knife Cut Through (Z): ON".into() } else { "Knife Cut Through: OFF (Surface)".into() })
        }
        "knife_axis_x" => {
            app.knife_axis_lock = if app.knife_axis_lock == Some(0) { None } else { Some(0) };
            if app.knife_axis_lock.is_some() { app.knife_angle_snap = false; }
            Ok(if app.knife_axis_lock == Some(0) { "Knife Lock: X Axis".into() } else { "Knife Axis: Free".into() })
        }
        "knife_axis_y" => {
            app.knife_axis_lock = if app.knife_axis_lock == Some(1) { None } else { Some(1) };
            if app.knife_axis_lock.is_some() { app.knife_angle_snap = false; }
            Ok(if app.knife_axis_lock == Some(1) { "Knife Lock: Y Axis".into() } else { "Knife Axis: Free".into() })
        }
        "knife_axis_z" => {
            app.knife_axis_lock = if app.knife_axis_lock == Some(2) { None } else { Some(2) };
            if app.knife_axis_lock.is_some() { app.knife_angle_snap = false; }
            Ok(if app.knife_axis_lock == Some(2) { "Knife Lock: Z Axis".into() } else { "Knife Axis: Free".into() })
        }
        "knife_angle" => {
            app.knife_angle_snap = !app.knife_angle_snap;
            if app.knife_angle_snap { app.knife_axis_lock = None; }
            Ok(if app.knife_angle_snap { "Knife Viewport 30° Snap: ON".into() } else { "Knife Angle Snap: OFF".into() })
        }
        "knife_cancel" => {
            app.active_tool = "select".into();
            app.reset_knife_state();
            Ok("Knife cancelled".into())
        }
        "knife_confirm" => {
            let cut_thru = app.knife_cut_through;
            let strokes: Vec<(Vec<Vec3>, Vec3)> = app.knife_strokes.iter()
                .filter(|(pts, _)| pts.len() >= 2)
                .cloned()
                .collect();
            app.active_tool = "select".into();
            app.reset_knife_state();
            if strokes.is_empty() {
                Ok("Knife: Draw at least 2 points".into())
            } else {
                app.scene.push_undo("Knife Cut");
                app.clear_sub_selection();
                if let Some(o) = app.scene.selected_mut() {
                    let v0 = o.mesh.vertices.len();
                    let f0 = o.mesh.faces.len();
                    o.mesh = poly_ops::knife_cut_mesh(&o.mesh, &strokes, cut_thru);
                    let dv = o.mesh.vertices.len().saturating_sub(v0);
                    let df = o.mesh.faces.len().saturating_sub(f0);
                    let new_f_end = o.mesh.faces.len();
                    if df == 0 {
                        Ok("Knife: No faces intersected".into())
                    } else {
                        if app.workspace_mode == "edit" {
                            for fi in f0.saturating_sub(1)..new_f_end {
                                app.selected_faces.insert(fi);
                            }
                        }
                        Ok(format!("Knife Cut: +{}v, +{}f", dv, df))
                    }
                } else {
                    Err("No object selected".into())
                }
            }
        }
        // Non-Destructive Modifier Stack (v3.0.0)
        "mod_stack_add_subsurf" => {
            app.scene.push_undo("Add Subsurf Modifier");
            if let Some(o) = app.scene.selected_mut() {
                o.modifiers.push(forgemesh_core::scene::ModifierEntry {
                    kind: forgemesh_core::scene::ModifierKind::Subsurf(1), enabled: true,
                });
                o.smooth_shaded = true;
                Ok("Added Live Subsurf Modifier".into())
            } else { Err("No object selected".into()) }
        }
        "mod_stack_add_solidify" => {
            app.scene.push_undo("Add Solidify Modifier");
            if let Some(o) = app.scene.selected_mut() {
                o.modifiers.push(forgemesh_core::scene::ModifierEntry {
                    kind: forgemesh_core::scene::ModifierKind::Solidify(0.14), enabled: true,
                });
                Ok("Added Live Solidify Modifier".into())
            } else { Err("No object selected".into()) }
        }
        "mod_stack_add_mirror" => {
            app.scene.push_undo("Add Mirror Modifier");
            if let Some(o) = app.scene.selected_mut() {
                o.modifiers.push(forgemesh_core::scene::ModifierEntry {
                    kind: forgemesh_core::scene::ModifierKind::Mirror(0), enabled: true,
                });
                Ok("Added Live Mirror X Modifier".into())
            } else { Err("No object selected".into()) }
        }
        "mod_stack_add_array" => {
            app.scene.push_undo("Add Array Modifier");
            if let Some(o) = app.scene.selected_mut() {
                o.modifiers.push(forgemesh_core::scene::ModifierEntry {
                    kind: forgemesh_core::scene::ModifierKind::ArrayLinear(3, 2.2), enabled: true,
                });
                Ok("Added Live Array 3x Modifier".into())
            } else { Err("No object selected".into()) }
        }
        "mod_stack_add_bevel" => {
            app.scene.push_undo("Add Bevel Modifier");
            if let Some(o) = app.scene.selected_mut() {
                o.modifiers.push(forgemesh_core::scene::ModifierEntry {
                    kind: forgemesh_core::scene::ModifierKind::Bevel(0.14), enabled: true,
                });
                Ok("Added Live Bevel Modifier".into())
            } else { Err("No object selected".into()) }
        }

        // Procedural PBR Shaders & Emission (v3.0.0)
        "mat_shader_cycle" => {
            if let Some(o) = app.scene.selected_mut() {
                o.material.shader = o.material.shader.next();
                Ok(format!("Shader: {}", o.material.shader.as_str()))
            } else { Err("No object selected".into()) }
        }
        "mat_scale_up" => {
            if let Some(o) = app.scene.selected_mut() {
                o.material.shader_scale = (o.material.shader_scale + 1.0).min(20.0);
                Ok(format!("Shader Scale: {:.1}", o.material.shader_scale))
            } else { Err("No object selected".into()) }
        }
        "mat_scale_down" => {
            if let Some(o) = app.scene.selected_mut() {
                o.material.shader_scale = (o.material.shader_scale - 1.0).max(1.0);
                Ok(format!("Shader Scale: {:.1}", o.material.shader_scale))
            } else { Err("No object selected".into()) }
        }
        "mat_emission_toggle" => {
            if let Some(o) = app.scene.selected_mut() {
                let on = o.material.emissive.r > 0.01 || o.material.emissive.g > 0.01 || o.material.emissive.b > 0.01;
                o.material.emissive = if on { Color::rgb(0.0, 0.0, 0.0) } else { o.material.base_color };
                Ok(if on { "Emission: OFF".into() } else { "Emission: ON".into() })
            } else { Err("No object selected".into()) }
        }

        // Shape Keys / Morph Targets (v3.0.0)
        "shapekey_add_inflate" => {
            app.scene.push_undo("Add Inflate Shape Key");
            if let Some(o) = app.scene.selected_mut() {
                let normals = o.mesh.compute_vertex_normals();
                let deltas: Vec<Vec3> = normals.iter().map(|&n| n * 0.35).collect();
                o.shape_keys.push(forgemesh_core::scene::ShapeKey { name: "Inflate".into(), deltas, weight: 0.6 });
                Ok("Added Shape Key: Inflate".into())
            } else { Err("No object selected".into()) }
        }
        "shapekey_add_twist" => {
            app.scene.push_undo("Add Twist Shape Key");
            if let Some(o) = app.scene.selected_mut() {
                let deltas: Vec<Vec3> = o.mesh.vertices.iter().map(|&v| {
                    let a = v.y * 0.75;
                    let nx = v.x * a.cos() - v.z * a.sin();
                    let nz = v.x * a.sin() + v.z * a.cos();
                    Vec3::new(nx - v.x, 0.0, nz - v.z)
                }).collect();
                o.shape_keys.push(forgemesh_core::scene::ShapeKey { name: "Twist".into(), deltas, weight: 0.6 });
                Ok("Added Shape Key: Twist".into())
            } else { Err("No object selected".into()) }
        }
        "shapekey_add_taper" => {
            app.scene.push_undo("Add Taper Shape Key");
            if let Some(o) = app.scene.selected_mut() {
                let deltas: Vec<Vec3> = o.mesh.vertices.iter().map(|&v| {
                    let s = (1.0 - v.y * 0.35).clamp(0.2, 1.8);
                    Vec3::new(v.x * s - v.x, 0.0, v.z * s - v.z)
                }).collect();
                o.shape_keys.push(forgemesh_core::scene::ShapeKey { name: "Taper".into(), deltas, weight: 0.6 });
                Ok("Added Shape Key: Taper".into())
            } else { Err("No object selected".into()) }
        }

        // Analytical 2-Bone IK Solver (v3.0.0)
        "bone_ik_reach" => {
            app.scene.push_undo("2-Bone IK Solve");
            let cyc = app.ik_cycle % 3;
            app.ik_cycle = app.ik_cycle.wrapping_add(1);
            let sel_b = app.selected_bone;
            if let Some(o) = app.scene.selected_mut() {
                if o.skeleton.bones.len() < 2 {
                    Err("Need 2+ bones for IK".into())
                } else {
                    let tip = sel_b.filter(|&i| i < o.skeleton.bones.len()).unwrap_or(o.skeleton.bones.len() - 1);
                    let base_tail = o.skeleton.bones[tip].rest_tail;
                    let offset = match cyc {
                        0 => Vec3::new(0.45, -0.25, 0.55),
                        1 => Vec3::new(-0.45, -0.20, 0.50),
                        _ => Vec3::new(0.0, -0.35, 0.65),
                    };
                    o.skeleton.solve_2bone_ik(tip, base_tail + offset);
                    Ok(format!("2-Bone IK Solved (Pose {})", cyc + 1))
                }
            } else { Err("No object selected".into()) }
        }

        other if other.starts_with("mod_stack_toggle:") => {
            if let Ok(idx) = other["mod_stack_toggle:".len()..].parse::<usize>() {
                if let Some(o) = app.scene.selected_mut() {
                    if let Some(m) = o.modifiers.get_mut(idx) {
                        m.enabled = !m.enabled;
                        Ok(format!("{}: {}", m.kind.label(), if m.enabled { "ON" } else { "OFF" }))
                    } else { Err("Invalid modifier index".into()) }
                } else { Err("No object selected".into()) }
            } else { Err("Bad modifier index".into()) }
        }
        other if other.starts_with("mod_stack_up:") => {
            if let Ok(idx) = other["mod_stack_up:".len()..].parse::<usize>() {
                if let Some(o) = app.scene.selected_mut() {
                    if idx > 0 && idx < o.modifiers.len() {
                        o.modifiers.swap(idx, idx - 1);
                        Ok("Moved Modifier Up".into())
                    } else { Ok("Already at top".into()) }
                } else { Err("No object selected".into()) }
            } else { Err("Bad modifier index".into()) }
        }
        other if other.starts_with("mod_stack_apply:") => {
            if let Ok(idx) = other["mod_stack_apply:".len()..].parse::<usize>() {
                app.scene.push_undo("Apply Modifier");
                if let Some(o) = app.scene.selected_mut() {
                    if idx < o.modifiers.len() {
                        let entry = o.modifiers.remove(idx);
                        o.mesh = entry.kind.apply(&o.mesh);
                        o.shape_keys.clear();
                        Ok(format!("Applied {}", entry.kind.label()))
                    } else { Err("Invalid modifier index".into()) }
                } else { Err("No object selected".into()) }
            } else { Err("Bad modifier index".into()) }
        }
        other if other.starts_with("mod_stack_remove:") => {
            if let Ok(idx) = other["mod_stack_remove:".len()..].parse::<usize>() {
                app.scene.push_undo("Remove Modifier");
                if let Some(o) = app.scene.selected_mut() {
                    if idx < o.modifiers.len() {
                        let entry = o.modifiers.remove(idx);
                        Ok(format!("Removed {}", entry.kind.label()))
                    } else { Err("Invalid modifier index".into()) }
                } else { Err("No object selected".into()) }
            } else { Err("Bad modifier index".into()) }
        }
        other if other.starts_with("shapekey_weight:") => {
            let parts: Vec<&str> = other["shapekey_weight:".len()..].split(':').collect();
            if parts.len() == 2 {
                if let (Ok(idx), Ok(w)) = (parts[0].parse::<usize>(), parts[1].parse::<f32>()) {
                    if let Some(o) = app.scene.selected_mut() {
                        if let Some(sk) = o.shape_keys.get_mut(idx) {
                            sk.weight = w.clamp(0.0, 1.0);
                            Ok(format!("{}: {:.2}", sk.name, sk.weight))
                        } else { Err("Invalid shape key".into()) }
                    } else { Err("No object selected".into()) }
                } else { Err("Bad shape key args".into()) }
            } else { Err("Bad shape key format".into()) }
        }
        other if other.starts_with("shapekey_remove:") => {
            if let Ok(idx) = other["shapekey_remove:".len()..].parse::<usize>() {
                app.scene.push_undo("Remove Shape Key");
                if let Some(o) = app.scene.selected_mut() {
                    if idx < o.shape_keys.len() {
                        let sk = o.shape_keys.remove(idx);
                        Ok(format!("Removed Shape Key: {}", sk.name))
                    } else { Err("Invalid shape key".into()) }
                } else { Err("No object selected".into()) }
            } else { Err("Bad shape key index".into()) }
        }
        _ => Err(format!("Unknown action: {}", id)),
    };

    app.rebuild_buffers();
    let msg = match res { Ok(s) => s, Err(e) => format!("ERR: {}", e) };
    CString::new(msg).unwrap().into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_import_model(
    filename: *const c_char,
    data: *const u8,
    len: usize,
    auto_fit: i32,
) -> *mut c_char {
    if data.is_null() || len == 0 {
        return CString::new("ERR: Empty 3D model file").unwrap().into_raw();
    }
    let fname = if filename.is_null() {
        "model.obj"
    } else {
        CStr::from_ptr(filename).to_str().unwrap_or("model.obj")
    };
    let bytes = slice::from_raw_parts(data, len);
    let mut app = state().lock().unwrap();
    if fname.to_ascii_lowercase().ends_with(".fmproj") {
        let text = String::from_utf8_lossy(bytes);
        let msg = match forgemesh_core::project::load_project_json(&text) {
            Ok(loaded_scene) => {
                let n_obj = loaded_scene.objects.len();
                app.scene = loaded_scene;
                app.camera_pov_mode = false;
                app.anim_playing = false;
                app.clear_sub_selection();
                app.rebuild_buffers();
                format!("Loaded Project ({} objects)", n_obj)
            }
            Err(e) => format!("ERR: {}", e),
        };
        return CString::new(msg).unwrap().into_raw();
    }
    let msg = match io::import_model(fname, bytes, auto_fit != 0) {
        Ok(model) => {
            let fmt = model.format.clone();
            let tris = model.total_triangles();
            let part_count = model.parts.len();
            app.scene.push_undo(&format!("Import {}", fmt));
            for part in model.parts {
                let id = app.scene.add_object(&part.name, part.mesh);
                if let Some(col) = part.base_color {
                    if let Some(obj) = app.scene.objects.iter_mut().find(|o| o.id == id) {
                        obj.material.base_color = col;
                    }
                }
            }
            app.clear_sub_selection();
            app.rebuild_buffers();
            if part_count > 1 {
                format!("Loaded {} ({} parts, {} tris)", fmt, part_count, tris)
            } else {
                format!("Loaded {} ({} tris)", fmt, tris)
            }
        }
        Err(e) => format!("ERR: {}", e),
    };
    CString::new(msg).unwrap().into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_import_obj(data: *const u8, len: usize) -> *mut c_char {
    if data.is_null() || len == 0 { return CString::new("ERR: Empty OBJ").unwrap().into_raw(); }
    let bytes = slice::from_raw_parts(data, len);
    let text = String::from_utf8_lossy(bytes);
    let mut app = state().lock().unwrap();
    let msg = match io::import_obj(&text) {
        Ok(mesh) => {
            let tris = mesh.triangulate().len();
            app.scene.push_undo("Import OBJ");
            app.scene.add_object("Imported_OBJ", mesh);
            app.clear_sub_selection();
            app.rebuild_buffers();
            format!("Loaded OBJ ({} tris)", tris)
        }
        Err(e) => format!("ERR: {}", e),
    };
    CString::new(msg).unwrap().into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_copy_vertices(dst: *mut f32, cap: usize) -> usize {
    let app = state().lock().unwrap();
    let n = app.last_vertex_buf.len().min(cap);
    if !dst.is_null() && n > 0 { std::ptr::copy_nonoverlapping(app.last_vertex_buf.as_ptr(), dst, n); }
    app.last_vertex_buf.len()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_copy_wireframe(dst: *mut f32, cap: usize) -> usize {
    let app = state().lock().unwrap();
    let n = app.last_wire_buf.len().min(cap);
    if !dst.is_null() && n > 0 { std::ptr::copy_nonoverlapping(app.last_wire_buf.as_ptr(), dst, n); }
    app.last_wire_buf.len()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_copy_sel_overlay(dst: *mut f32, cap: usize) -> usize {
    let app = state().lock().unwrap();
    let n = app.last_sel_overlay_buf.len().min(cap);
    if !dst.is_null() && n > 0 { std::ptr::copy_nonoverlapping(app.last_sel_overlay_buf.as_ptr(), dst, n); }
    app.last_sel_overlay_buf.len()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_copy_edit_points(dst: *mut f32, cap: usize) -> usize {
    let app = state().lock().unwrap();
    let n = app.last_edit_points_buf.len().min(cap);
    if !dst.is_null() && n > 0 { std::ptr::copy_nonoverlapping(app.last_edit_points_buf.as_ptr(), dst, n); }
    app.last_edit_points_buf.len()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_copy_gizmo(dst: *mut f32, cap: usize) -> usize {
    let app = state().lock().unwrap();
    let n = app.last_gizmo_buf.len().min(cap);
    if !dst.is_null() && n > 0 { std::ptr::copy_nonoverlapping(app.last_gizmo_buf.as_ptr(), dst, n); }
    app.last_gizmo_buf.len()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_copy_export(dst: *mut u8, cap: usize) -> usize {
    let app = state().lock().unwrap();
    let n = app.last_export_buf.len().min(cap);
    if !dst.is_null() && n > 0 { std::ptr::copy_nonoverlapping(app.last_export_buf.as_ptr(), dst, n); }
    app.last_export_buf.len()
}

#[no_mangle]
pub extern "C" fn forgemesh_dock_tools_json() -> *mut c_char {
    let app = state().lock().unwrap();
    let tools: &[(&str, &str)] = match app.workspace_mode.as_str() {
        "object" => &[
            ("select", "Select"), ("gizmo", "Gizmo"), ("move", "Move"), ("rotate", "Rotate"), ("scale", "Scale"),
            ("knife", "Knife"), ("duplicate", "Dup"), ("join_all", "Join"), ("toggle_shade", "Shade"), ("delete_obj", "Delete"),
        ],
        "edit" => &[
            ("sub_vert", "Vert"), ("sub_edge", "Edge"), ("sub_face", "Face"), ("select_all", "All"),
            ("gizmo", "Gizmo"), ("move", "Move"), ("scale", "Scale"), ("knife", "Knife"),
            ("extrude", "Extrude"), ("inset", "Inset"), ("bevel", "Bevel"), ("loop_cut", "LoopCut"),
            ("subdivide", "Subdiv"), ("poke", "Poke"), ("triangulate", "Triang"), ("smooth", "Smooth"),
            ("deform_twist", "Twist"), ("deform_taper", "Taper"), ("deform_bend", "Bend"),
            ("flip_normals", "FlipN"), ("delete_face", "DelFace"),
        ],
        "sculpt" => &[
            ("brush_clay", "Clay"), ("brush_inflate", "Inflate"), ("brush_grab", "Grab"),
            ("brush_smooth", "Smooth"), ("brush_flatten", "Flatten"), ("brush_crease", "Crease"),
            ("toggle_sym_x", "Sym X"), ("brush_size_down", "Size-"), ("brush_size_up", "Size+"), ("sculpt_remesh", "Remesh"),
        ],
        "voxel" => &[
            ("voxel_add", "Place"), ("voxel_remove", "Erase"), ("stud_brick", "Stud 2x4"),
        ],
        "paint" => &[
            ("edit_paint_brush", "Brush"), ("edit_paint_bucket", "Bucket"), ("edit_paint_smudge", "Smudge"),
            ("edit_paint_erase", "Erase"), ("edit_paint_eyedrop", "PickCol"), ("edit_paint_grad", "Grad"),
            ("paint_fill", "FillAll"), ("paint_color_wheel", "Color"),
            ("brush_size_down", "Size-"), ("brush_size_up", "Size+"),
        ],
        "animate" => &[
            ("select", "Select"), ("gizmo", "Gizmo"), ("move", "Move"), ("rotate", "Rotate"), ("scale", "Scale"),
            ("duplicate", "Dup"), ("toggle_shade", "Shade"), ("delete_obj", "Delete"),
        ],
        "rig" => &[
            ("bone_add", "AddBone"), ("bone_place", "DrawBone"), ("bone_extrude", "Extrude"),
            ("bone_select", "Select"), ("move", "MoveTip"), ("rotate", "Pose"), ("bone_subdiv", "Subdiv"),
            ("bone_mirror", "Sym X"), ("bone_ik_reach", "IK"), ("bone_bind", "Bind"), ("bone_humanoid", "Human"),
            ("bone_reset_pose", "Reset"), ("bone_delete", "Del"),
        ],
        "uv" => &[
            ("uv_smart", "Smart"), ("uv_planar", "Planar"), ("uv_cyl", "Cyl"),
            ("uv_sphere", "Sphere"), ("uv_rot_90", "Rot90"), ("uv_flip_u", "FlipU"),
            ("uv_pack", "Pack"), ("uv_checker", "Check"),
            ("retopo_decimate", "Decim"), ("retopo_quad", "Quads"),
            ("retopo_remesh", "Remesh"), ("retopo_relax", "Relax"), ("retopo_weld", "Weld"),
        ],
        "render" => &[
            ("render_snap", "Render"), ("cam_pov", "Cam POV"), ("cam_align_view", "AlignCam"),
            ("render_quad", "4-View"), ("render_res_cycle", "Res"), ("render_bg_toggle", "Alpha"),
            ("render_clay_toggle", "Clay"), ("light_env_cycle", "HDRI"),
            ("export_glb", "GLB"), ("export_fbx", "FBX"), ("export_usda", "USD"),
        ],
        _ => &[("select", "Select")],
    };
    let active = &app.active_tool;
    let sub = &app.sub_select_mode;
    let items: Vec<String> = tools
        .iter()
        .map(|(id, label)| {
            if *id == "knife" && active.as_str() == "knife" && app.knife_strokes.iter().any(|(pts, _)| pts.len() >= 2) {
                return r#"{"id":"knife_confirm","label":"Cut ✓","active":true}"#.to_string();
            }
            let is_act = *id == active.as_str()
                || (*id == "sub_vert" && sub == "vert")
                || (*id == "sub_edge" && sub == "edge")
                || (*id == "sub_face" && sub == "face")
                || (*id == "toggle_sym_x" && app.symmetry_x)
                || (*id == "rig_play" && app.anim_playing)
                || (*id == "anim_auto_key" && app.scene.timeline.auto_key)
                || (*id == "anim_onion" && app.scene.timeline.onion_skin)
                || (*id == "render_bg_toggle" && app.scene.render_settings.transparent_bg)
                || (*id == "render_clay_toggle" && app.scene.render_settings.clay_pass)
                || (*id == "uv_checker" && app.uv_checker)
                || (*id == "cam_pov" && app.camera_pov_mode);
            format!(r#"{{"id":"{}","label":"{}","active":{}}}"#, id, label, is_act)
        })
        .collect();
    CString::new(format!("[{}]", items.join(","))).unwrap().into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_free_string(ptr: *mut c_char) {
    if !ptr.is_null() { let _ = CString::from_raw(ptr); }
}

// ========================== GAUNTLET INTEGRATION TESTS ==========================

// ========================== WGPU NATIVE SURFACE C-ABI ==========================

#[no_mangle]
pub extern "C" fn forgemesh_wgpu_surface_create(native_window: *mut c_void, width: i32, height: i32) -> i32 {
    if native_window.is_null() { return 0; }
    let mut slot = renderer_slot().lock().unwrap();
    // Drop any previous surface cleanly before creating new one
    *slot = None;
    match WgpuRendererHost::create(native_window, width.max(1) as u32, height.max(1) as u32) {
        Ok(host) => {
            *slot = Some(host);
            1
        }
        Err(_) => 0,
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_wgpu_surface_resize(width: i32, height: i32) {
    let mut slot = renderer_slot().lock().unwrap();
    if let Some(ref mut host) = *slot {
        host.resize(width.max(1) as u32, height.max(1) as u32);
    }
}

#[no_mangle]
pub extern "C" fn forgemesh_wgpu_surface_destroy() {
    let mut slot = renderer_slot().lock().unwrap();
    *slot = None;
}

#[no_mangle]
pub extern "C" fn forgemesh_wgpu_set_wireframe(enabled: i32) {
    let mut app = state().lock().unwrap();
    app.wireframe_overlay = enabled != 0;
}

#[no_mangle]
pub extern "C" fn forgemesh_wgpu_backend_info() -> *mut c_char {
    let slot = renderer_slot().lock().unwrap();
    let label = slot
        .as_ref()
        .map(|h| h.renderer.backend_label.clone())
        .unwrap_or_else(|| "wgpu (initializing)".to_string());
    CString::new(label).unwrap().into_raw()
}

#[no_mangle]
pub extern "C" fn forgemesh_wgpu_render_frame(dt_sec: f32) -> i32 {
    let mut slot = renderer_slot().lock().unwrap();
    let host = match slot.as_mut() {
        Some(h) => h,
        None => return 0,
    };

    let aspect = host.aspect();
    let (vp, eye, shading_mode, wire_ov, show_grid, env_preset, env_params, l_pos, l_col, comp_a, comp_b, needs_upload, needs_gz_only, gen, gz_gen, mesh_b, wire_b, sel_b, pts_b, gz_b, gz_solid_b, atlas_b, atlas_w, atlas_h) = {
        let mut app = state().lock().unwrap();
        app.step_tweens(dt_sec);
        if app.scene.vfx.playing {
            if app.scene.vfx.step(dt_sec.clamp(0.001, 0.05)) {
                app.rebuild_buffers();
            }
        }
        if app.anim_playing {
            let dt = dt_sec.clamp(0.0, 0.1);
            let fps = app.scene.timeline.fps.max(1.0);
            let start = app.scene.timeline.start_frame as f32;
            let end = app.scene.timeline.end_frame as f32;
            let mut next_frame = app.scene.timeline.current_frame + dt * fps;
            if next_frame > end {
                if app.scene.timeline.loop_playback {
                    next_frame = start + (next_frame - end);
                } else {
                    next_frame = end;
                    app.anim_playing = false;
                }
            }
            app.evaluate_timeline_frame(next_frame);
            app.rebuild_buffers();
        }
        let (vp_mat, eye_v, _, _, _) = app.effective_view_proj(aspect);
        let vp_m = vp_mat.m;
        let l = &app.scene.lighting;
        let comp = &app.scene.vfx.compositor;
        let comp_node_on = comp.enabled && app.scene.vfx.node_enabled("Compositor");
        let eff_exposure = if comp_node_on { l.exposure * comp.exposure } else { l.exposure };
        let env_p = [eff_exposure, l.ibl_strength, l.ao_strength, app.anim_time];
        let comp_a_v = [comp.bloom, comp.contrast, comp.saturation, comp.vignette];
        let comp_b_v = [comp.tint[0], comp.tint[1], comp.tint[2], if comp_node_on { 1.0 } else { 0.0 }];
        let mut l_pos = [[0.0f32; 4]; 4];
        let mut l_col = [[0.0f32; 4]; 4];
        let az = l.sun_azimuth_deg.to_radians();
        let (sa, ca) = (az.sin(), az.cos());
        for (i, li) in l.lights.iter().take(4).enumerate() {
            if !li.enabled { continue; }
            let mut p = li.position;
            if li.kind == LightKind::Sun {
                let rx = p.x * ca - p.z * sa;
                let rz = p.x * sa + p.z * ca;
                p = Vec3::new(rx, p.y, rz);
            }
            l_pos[i] = [p.x, p.y, p.z, li.kind.as_f32()];
            l_col[i] = [li.color[0], li.color[1], li.color[2], li.intensity];
        }
        let s_grid = app.scene.render_settings.show_grid;
        let ep = l.env_preset as u32;
        // Only rebuild 3D solid gizmo when camera zoom or (for Rotate trackball) camera orbit actually changed
        if matches!(app.active_tool.as_str(), "move" | "rotate" | "scale" | "gizmo") && app.scene.selected().is_some() {
            let dist_diff = (app.camera.distance - app.last_gizmo_cam_dist).abs();
            let cam_rot_diff = (app.camera.yaw_deg - app.last_gizmo_cam_yaw).abs()
                + (app.camera.pitch_deg - app.last_gizmo_cam_pitch).abs();
            let need_dist = dist_diff > (app.last_gizmo_cam_dist * 0.03).max(0.05);
            let need_rot = app.active_tool == "rotate" && cam_rot_diff > 1.5;
            if need_dist || need_rot {
                let t = if app.anim_playing || app.anim_time > 0.0001 { Some(app.anim_time) } else { None };
                app.rebuild_gizmo_solid_buf(t);
            }
        }
        let needs = host.renderer.last_generation != app.scene_generation;
        let needs_gz = !needs && host.renderer.last_gizmo_generation != app.gizmo_generation;
        if needs {
            (
                vp_m, [eye_v.x, eye_v.y, eye_v.z], app.shading_mode, app.wireframe_overlay,
                s_grid, ep, env_p, l_pos, l_col, comp_a_v, comp_b_v, true, false,
                app.scene_generation, app.gizmo_generation,
                app.last_vertex_buf.clone(), app.last_wire_buf.clone(),
                app.last_sel_overlay_buf.clone(), app.last_edit_points_buf.clone(),
                app.last_gizmo_buf.clone(), app.last_gizmo_solid_buf.clone(),
                app.last_atlas_rgba.clone(),
                app.last_atlas_w,
                app.last_atlas_h,
            )
        } else if needs_gz {
            (
                vp_m, [eye_v.x, eye_v.y, eye_v.z], app.shading_mode, app.wireframe_overlay,
                s_grid, ep, env_p, l_pos, l_col, comp_a_v, comp_b_v, false, true,
                app.scene_generation, app.gizmo_generation,
                Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), app.last_gizmo_solid_buf.clone(),
                Vec::new(), 0u32, 0u32,
            )
        } else {
            (
                vp_m, [eye_v.x, eye_v.y, eye_v.z], app.shading_mode, app.wireframe_overlay,
                s_grid, ep, env_p, l_pos, l_col, comp_a_v, comp_b_v, false, false,
                app.scene_generation, app.gizmo_generation,
                Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
                Vec::new(), 0u32, 0u32,
            )
        }
    };

    if needs_upload {
        host.upload_geometry(gen, &mesh_b, &wire_b, &sel_b, &pts_b, &gz_b, &gz_solid_b, &atlas_b, atlas_w, atlas_h);
        host.renderer.last_gizmo_generation = gz_gen;
    } else if needs_gz_only {
        host.upload_gizmo_solid(gz_gen, &gz_solid_b);
    }
    host.render(vp, eye, shading_mode, wire_ov, show_grid, env_preset, env_params, l_pos, l_col, comp_a, comp_b)
}

// ========================== 3D SOLID GIZMO GEOMETRY BUILDERS ==========================

#[inline]
fn push_gizmo_vert(buf: &mut Vec<f32>, p: Vec3, n: Vec3, rgba: [f32; 4]) {
    buf.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, rgba[0], rgba[1], rgba[2], rgba[3]]);
}

#[inline]
fn push_gizmo_tri(buf: &mut Vec<f32>, a: Vec3, b: Vec3, c: Vec3, n: Vec3, rgba: [f32; 4]) {
    push_gizmo_vert(buf, a, n, rgba);
    push_gizmo_vert(buf, b, n, rgba);
    push_gizmo_vert(buf, c, n, rgba);
}

fn gizmo_basis(axis: Vec3) -> (Vec3, Vec3, Vec3) {
    let d = if axis.length() > 1e-5 { axis.normalize() } else { Vec3::Z };
    let ref_v = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = d.cross(ref_v).normalize();
    let v = d.cross(u).normalize();
    (d, u, v)
}

fn push_gizmo_cylinder(buf: &mut Vec<f32>, p0: Vec3, p1: Vec3, radius: f32, segs: usize, rgba: [f32; 4]) {
    let delta = p1 - p0;
    if delta.length() < 1e-5 { return; }
    let (_, u, v) = gizmo_basis(delta);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let n0 = (u * a0.cos() + v * a0.sin()).normalize();
        let n1 = (u * a1.cos() + v * a1.sin()).normalize();
        let b0 = p0 + n0 * radius;
        let b1 = p0 + n1 * radius;
        let t0 = p1 + n0 * radius;
        let t1 = p1 + n1 * radius;
        push_gizmo_vert(buf, b0, n0, rgba);
        push_gizmo_vert(buf, b1, n1, rgba);
        push_gizmo_vert(buf, t1, n1, rgba);
        push_gizmo_vert(buf, b0, n0, rgba);
        push_gizmo_vert(buf, t1, n1, rgba);
        push_gizmo_vert(buf, t0, n0, rgba);
    }
}

fn push_gizmo_cone(buf: &mut Vec<f32>, base: Vec3, tip: Vec3, radius: f32, segs: usize, rgba: [f32; 4]) {
    let axis = tip - base;
    let h = axis.length();
    if h < 1e-5 { return; }
    let (d, u, v) = gizmo_basis(axis);
    let slope = radius / h;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let r0 = u * a0.cos() + v * a0.sin();
        let r1 = u * a1.cos() + v * a1.sin();
        let n0 = (r0 + d * slope).normalize();
        let n1 = (r1 + d * slope).normalize();
        let n_tip = ((r0 + r1) * 0.5 + d * slope).normalize();
        let p0 = base + r0 * radius;
        let p1 = base + r1 * radius;
        // Conical side
        push_gizmo_vert(buf, p0, n0, rgba);
        push_gizmo_vert(buf, p1, n1, rgba);
        push_gizmo_vert(buf, tip, n_tip, rgba);
        // Closed base cap
        push_gizmo_tri(buf, base, p1, p0, -d, rgba);
    }
}

fn push_gizmo_box(buf: &mut Vec<f32>, c: Vec3, hs: f32, rgba: [f32; 4]) {
    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (-Vec3::X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (-Vec3::Y, Vec3::X, Vec3::Z),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (-Vec3::Z, Vec3::Y, Vec3::X),
    ];
    for (n, u, v) in faces {
        let fc = c + n * hs;
        let p00 = fc - u * hs - v * hs;
        let p10 = fc + u * hs - v * hs;
        let p11 = fc + u * hs + v * hs;
        let p01 = fc - u * hs + v * hs;
        push_gizmo_tri(buf, p00, p10, p11, n, rgba);
        push_gizmo_tri(buf, p00, p11, p01, n, rgba);
    }
}

fn push_gizmo_sphere(buf: &mut Vec<f32>, c: Vec3, r: f32, rgba: [f32; 4]) {
    let rings = 8usize;
    let sectors = 14usize;
    for i in 0..rings {
        let phi0 = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / rings as f32);
        let phi1 = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * ((i + 1) as f32 / rings as f32);
        for j in 0..sectors {
            let th0 = std::f32::consts::TAU * (j as f32 / sectors as f32);
            let th1 = std::f32::consts::TAU * ((j + 1) as f32 / sectors as f32);
            let n00 = Vec3::new(phi0.cos() * th0.cos(), phi0.sin(), phi0.cos() * th0.sin());
            let n10 = Vec3::new(phi0.cos() * th1.cos(), phi0.sin(), phi0.cos() * th1.sin());
            let n11 = Vec3::new(phi1.cos() * th1.cos(), phi1.sin(), phi1.cos() * th1.sin());
            let n01 = Vec3::new(phi1.cos() * th0.cos(), phi1.sin(), phi1.cos() * th0.sin());
            push_gizmo_vert(buf, c + n00 * r, n00, rgba);
            push_gizmo_vert(buf, c + n10 * r, n10, rgba);
            push_gizmo_vert(buf, c + n11 * r, n11, rgba);
            push_gizmo_vert(buf, c + n00 * r, n00, rgba);
            push_gizmo_vert(buf, c + n11 * r, n11, rgba);
            push_gizmo_vert(buf, c + n01 * r, n01, rgba);
        }
    }
}

fn push_gizmo_torus(
    buf: &mut Vec<f32>,
    c: Vec3,
    axis: Vec3,
    major_r: f32,
    minor_r: f32,
    major_segs: usize,
    minor_segs: usize,
    rgba: [f32; 4],
) {
    let (d, u, v) = gizmo_basis(axis);
    for i in 0..major_segs {
        let a0 = (i as f32 / major_segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / major_segs as f32) * std::f32::consts::TAU;
        let rad0 = u * a0.cos() + v * a0.sin();
        let rad1 = u * a1.cos() + v * a1.sin();
        let rc0 = c + rad0 * major_r;
        let rc1 = c + rad1 * major_r;
        for j in 0..minor_segs {
            let b0 = (j as f32 / minor_segs as f32) * std::f32::consts::TAU;
            let b1 = ((j + 1) as f32 / minor_segs as f32) * std::f32::consts::TAU;
            let n00 = (rad0 * b0.cos() + d * b0.sin()).normalize();
            let n01 = (rad0 * b1.cos() + d * b1.sin()).normalize();
            let n10 = (rad1 * b0.cos() + d * b0.sin()).normalize();
            let n11 = (rad1 * b1.cos() + d * b1.sin()).normalize();
            push_gizmo_vert(buf, rc0 + n00 * minor_r, n00, rgba);
            push_gizmo_vert(buf, rc1 + n10 * minor_r, n10, rgba);
            push_gizmo_vert(buf, rc1 + n11 * minor_r, n11, rgba);
            push_gizmo_vert(buf, rc0 + n00 * minor_r, n00, rgba);
            push_gizmo_vert(buf, rc1 + n11 * minor_r, n11, rgba);
            push_gizmo_vert(buf, rc0 + n01 * minor_r, n01, rgba);
        }
    }
}

fn push_gizmo_plane_quad(buf: &mut Vec<f32>, c: Vec3, u: Vec3, v: Vec3, d0: f32, d1: f32, rgba: [f32; 4]) {
    let n = u.cross(v).normalize();
    let p00 = c + u * d0 + v * d0;
    let p10 = c + u * d1 + v * d0;
    let p11 = c + u * d1 + v * d1;
    let p01 = c + u * d0 + v * d1;
    push_gizmo_tri(buf, p00, p10, p11, n, rgba);
    push_gizmo_tri(buf, p00, p11, p01, n, rgba);
}

#[cfg(test)]
mod gauntlet_tests {
    use super::*;

    fn run_action(id: &str) -> String {
        let c = CString::new(id).unwrap();
        unsafe {
            let ptr = forgemesh_dispatch_action(c.as_ptr());
            let s = CStr::from_ptr(ptr).to_str().unwrap().to_string();
            forgemesh_free_string(ptr);
            s
        }
    }

    fn get_hierarchy() -> String {
        unsafe {
            let ptr = forgemesh_scene_hierarchy_json();
            let s = CStr::from_ptr(ptr).to_str().unwrap().to_string();
            forgemesh_free_string(ptr);
            s
        }
    }

    fn get_timeline() -> String {
        unsafe {
            let ptr = forgemesh_timeline_json();
            let s = CStr::from_ptr(ptr).to_str().unwrap().to_string();
            forgemesh_free_string(ptr);
            s
        }
    }

    #[test]
    fn gauntlet_full_studio_end_to_end() {
        // 1. Default Cube boot & Explorer JSON
        assert!(forgemesh_init() >= 1);
        let msg = run_action("new_default_cube");
        assert!(msg.contains("Default Cube"), "msg={}", msg);
        let hier = get_hierarchy();
        assert!(hier.contains(r#""name":"Cube""#), "hier={}", hier);
        assert!(hier.contains(r#""verts":8"#), "hier={}", hier);
        assert!(hier.contains(r#""faces":6"#), "hier={}", hier);

        let vlen = unsafe { forgemesh_copy_vertices(std::ptr::null_mut(), 0) };
        assert!(vlen >= 36 * 12 && vlen % 12 == 0, "vlen={}", vlen);

        // 2. Explorer select, rename, visibility, transform, material
        let add_msg = run_action("add_monkey");
        assert!(!add_msg.starts_with("ERR"), "{}", add_msg);
        let hier2 = get_hierarchy();
        assert!(hier2.contains("Suzanne"), "hier2={}", hier2);
        assert_eq!(forgemesh_select_object(1), 1);
        let rename_c = CString::new("Hero_Cube").unwrap();
        assert_eq!(unsafe { forgemesh_rename_object(1, rename_c.as_ptr()) }, 1);
        assert_eq!(forgemesh_toggle_visibility(1), 0);
        assert_eq!(forgemesh_toggle_visibility(1), 1);
        assert_eq!(forgemesh_set_transform(1, 1.5, 0.5, -0.5, 15.0, 30.0, 0.0, 1.2, 1.2, 1.2), 1);
        assert_eq!(forgemesh_set_material(1, 0.9, 0.4, 0.2, 0.85, 0.22), 1);
        let hier3 = get_hierarchy();
        assert!(hier3.contains("Hero_Cube"), "hier3={}", hier3);
        assert!(hier3.contains("0.850"), "metallic missing in {}", hier3);

        // 3. Edit Mode real per-face selection + targeted Extrude + Inset + Delete Face
        run_action("new_default_cube");
        run_action("mode_edit");
        forgemesh_viewport_touch(0, 0.0, 0.0, 0.0, 0.0, 1.77);
        let hier_edit = get_hierarchy();
        assert!(hier_edit.contains(r#""sel_faces":1"#), "face pick failed: {}", hier_edit);
        let ext = run_action("extrude");
        assert!(ext.contains("Extruded 1 face"), "ext={}", ext);
        let ins = run_action("inset");
        assert!(ins.contains("Inset 1 face"), "ins={}", ins);
        let del_f = run_action("delete_face");
        assert!(del_f.contains("Deleted 1 face"), "del_f={}", del_f);

        // 4. Edit Mode Vertex Select + Select All
        run_action("sub_vert");
        let sel_all = run_action("select_all");
        assert!(sel_all.contains("Selected All"), "sel_all={}", sel_all);
        let pts_len = unsafe { forgemesh_copy_edit_points(std::ptr::null_mut(), 0) };
        assert!(pts_len > 0 && pts_len % 6 == 0, "edit points len={}", pts_len);

        // 5. Film Animator Editor + Real Animated GLB / FBX / USDA Export
        run_action("new_default_cube");
        run_action("mode_animate");
        assert_eq!(forgemesh_set_frame(1.0), 1);
        assert!(!run_action("anim_key_insert").starts_with("ERR"));
        assert!(!run_action("anim_cam_key").starts_with("ERR"));
        assert_eq!(forgemesh_set_frame(48.0), 48);
        assert_eq!(forgemesh_set_transform(1, 2.4, 1.5, 0.0, 0.0, 180.0, 0.0, 1.4, 1.4, 1.4), 1);
        assert!(!run_action("anim_key_insert").starts_with("ERR"));
        assert!(!run_action("anim_onion").starts_with("ERR"));
        // Scrub to midpoint F24 -> interpolated position should be near x=1.2
        assert_eq!(forgemesh_set_frame(24.0), 24);
        let tl_json = get_timeline();
        assert!(tl_json.contains(r#""obj_keys":[1,48]"#), "tl={}", tl_json);
        assert!(tl_json.contains(r#""onion_skin":true"#), "tl={}", tl_json);

        // Verify Animated GLB contains real glTF 2.0 "animations" chunk
        let glb_msg = run_action("export_glb");
        assert!(glb_msg.contains("1 anim"), "glb_msg={}", glb_msg);
        let glb_len = unsafe { forgemesh_copy_export(std::ptr::null_mut(), 0) };
        let mut glb = vec![0u8; glb_len];
        unsafe { forgemesh_copy_export(glb.as_mut_ptr(), glb_len); }
        assert!(glb.len() > 64 && &glb[0..4] == b"glTF", "Invalid GLB header");
        let glb_str = String::from_utf8_lossy(&glb);
        assert!(glb_str.contains(r#""animations""#) && glb_str.contains(r#""translation""#), "Missing glTF animations");

        // Verify Animated FBX 7.4 contains AnimationStack + AnimationCurve + KeyValueFloat
        let fbx_msg = run_action("export_fbx");
        assert!(fbx_msg.contains("1 anim"), "fbx_msg={}", fbx_msg);
        let fbx_len = unsafe { forgemesh_copy_export(std::ptr::null_mut(), 0) };
        let mut fbx = vec![0u8; fbx_len];
        unsafe { forgemesh_copy_export(fbx.as_mut_ptr(), fbx_len); }
        let fbx_str = String::from_utf8_lossy(&fbx);
        assert!(fbx_str.contains("AnimationStack") && fbx_str.contains("AnimationCurve:") && fbx_str.contains("KeyValueFloat"), "Missing FBX animation curves");

        // Verify Animated USD (.usda) contains timeSamples
        let usd_msg = run_action("export_usda");
        assert!(usd_msg.contains("1 anim"), "usd_msg={}", usd_msg);
        let usd_len = unsafe { forgemesh_copy_export(std::ptr::null_mut(), 0) };
        let mut usd = vec![0u8; usd_len];
        unsafe { forgemesh_copy_export(usd.as_mut_ptr(), usd_len); }
        let usd_str = String::from_utf8_lossy(&usd);
        assert!(usd_str.contains("#usda 1.0") && usd_str.contains("timeSamples"), "Missing USD timeSamples");

        // Verify Quick Film Presets & playback tick
        assert!(!run_action("anim_preset_bounce").starts_with("ERR"));
        assert_eq!(forgemesh_tick(0.05), 1);
        assert!(!run_action("anim_stop").starts_with("ERR"));

        // 6. All 13 Add Primitives + Modifiers + Exports + All 8 Workspace Modes
        for prim in [
            "add_plane", "add_cube", "add_circle", "add_uv_sphere", "add_icosphere", "add_cylinder", "add_cone",
            "add_torus", "add_grid", "add_monkey", "stud_brick", "cad_gear", "cad_tube",
        ] {
            let r = run_action(prim);
            assert!(!r.starts_with("ERR"), "prim {} failed: {}", prim, r);
        }
        for mode in ["mode_object", "mode_edit", "mode_sculpt", "mode_voxel", "mode_paint", "mode_animate", "mode_rig", "mode_render", "mode_uv"] {
            run_action(mode);
            let dock = unsafe {
                let p = forgemesh_dock_tools_json();
                let s = CStr::from_ptr(p).to_str().unwrap().to_string();
                forgemesh_free_string(p);
                s
            };
            assert!(dock.starts_with('[') && dock.ends_with(']') && dock.len() > 10, "dock for {}: {}", mode, dock);
        }

        // 7. v4.0 Blender-level native_exec (Lathe, Sweep, 2D Extrude, Native Mesh, Modifier Stack, bmesh edit_elements, CSG Boolean, Exact Camera, Shaders)
        let r_lathe = native_exec::execute_json_command(r#"{"cmd":"create_lathe","name":"Vase","profile":[[0.0,0.0],[0.5,0.0],[0.6,0.4],[0.3,0.9],[0.45,1.2]],"segments":20,"shader":"marble","smooth_shaded":true}"#);
        assert!(r_lathe.contains(r#""ok":true"#) && r_lathe.contains(r#""name":"Vase""#), "lathe={}", r_lathe);

        let r_sweep = native_exec::execute_json_command(r#"{"cmd":"create_sweep","name":"CurvedPipe","path":[[0,0,0],[0.5,0.6,0],[1.2,0.8,0.4],[1.8,0.2,0.8]],"radius":0.12,"profile_segments":10,"smooth_subdivs":4,"scales":[1.0,0.8,0.6,0.4],"twists_deg":[0,30,60,90]}"#);
        assert!(r_sweep.contains(r#""ok":true"#), "sweep={}", r_sweep);

        let r_ext2d = native_exec::execute_json_command(r#"{"cmd":"create_extrude_2d","name":"Shield","polygon":[[-0.5,-0.5],[0.5,-0.5],[0.6,0.2],[0.0,0.7],[-0.6,0.2]],"depth":0.2,"bevel_size":0.04,"bevel_segments":2}"#);
        assert!(r_ext2d.contains(r#""ok":true"#), "ext2d={}", r_ext2d);

        let r_mesh = native_exec::execute_json_command(r#"{"cmd":"create_mesh","name":"TriPrism","vertices":[[0,0,0],[1,0,0],[0.5,0,1],[0,1,0],[1,1,0],[0.5,1,1]],"faces":[[0,2,1],[3,4,5],[0,1,4,3],[1,2,5,4],[2,0,3,5]]}"#);
        assert!(r_mesh.contains(r#""ok":true"#), "mesh={}", r_mesh);

        let r_mod1 = native_exec::execute_json_command(r#"{"cmd":"modifier","action":"add","kind":"array_radial","count":4,"radius":0.8}"#);
        assert!(r_mod1.contains(r#""ok":true"#), "mod1={}", r_mod1);
        let r_mod2 = native_exec::execute_json_command(r#"{"cmd":"modifier","action":"add","kind":"twist","angle":45}"#);
        assert!(r_mod2.contains(r#""ok":true"#), "mod2={}", r_mod2);
        let r_mod3 = native_exec::execute_json_command(r#"{"cmd":"modifier","action":"apply"}"#);
        assert!(r_mod3.contains(r#""ok":true"#), "mod3={}", r_mod3);

        let r_el = native_exec::execute_json_command(r#"{"cmd":"edit_elements","select_by":"top","op":"extrude","distance":0.3}"#);
        assert!(r_el.contains(r#""ok":true"#), "el={}", r_el);

        let r_a = native_exec::execute_json_command(r#"{"cmd":"create_extrude_2d","name":"BlockA","polygon":[[-1,-1],[1,-1],[1,1],[-1,1]],"depth":2.0}"#);
        let r_b = native_exec::execute_json_command(r#"{"cmd":"create_lathe","name":"HoleB","profile":[[0.5,-1.2],[0.5,1.2]],"segments":12}"#);
        assert!(r_a.contains(r#""ok":true"#) && r_b.contains(r#""ok":true"#));
        let extract_id = |j: &str| -> u64 {
            let p = j.find(r#""id":"#).unwrap() + 5;
            let rest = &j[p..];
            let end = rest.find(',').unwrap();
            rest[..end].parse().unwrap()
        };
        let id_a = extract_id(&r_a);
        let id_b = extract_id(&r_b);
        let r_bool = native_exec::execute_json_command(&format!(r#"{{"cmd":"boolean_op","target_id":{},"cutter_id":{},"op":"subtract","resolution":14}}"#, id_a, id_b));
        assert!(r_bool.contains(r#""ok":true"#), "bool={}", r_bool);

        let r_cam = native_exec::execute_json_command(r#"{"cmd":"set_camera_exact","yaw_deg":45,"pitch_deg":20,"distance":5.0,"target":[0,0.5,0]}"#);
        assert!(r_cam.contains(r#""ok":true"#), "cam={}", r_cam);
        let r_mat = native_exec::execute_json_command(&format!(r#"{{"cmd":"set_material_ex","id":{},"shader":"carbon","shader_scale":6.0,"metallic":0.8,"roughness":0.25,"smooth_shaded":true}}"#, id_a));
        assert!(r_mat.contains(r#""ok":true"#), "mat={}", r_mat);

        // 9. v4.5.0 Smooth SDF Sculpt / Metaballs (Surface Nets)
        let r_sdf = native_exec::execute_json_command(r#"{"cmd":"create_sdf_sculpt","name":"OrganicBlob","resolution":20,"smooth_iters":1,"primitives":[{"shape":"sphere","center":[0,0,0],"radius":0.6,"op":"union"},{"shape":"sphere","center":[0,0.65,0],"radius":0.42,"op":"smooth_union","blend_k":0.2},{"shape":"capsule","a":[-0.5,0.2,0],"b":[0.5,0.2,0],"radius":0.16,"op":"smooth_union","blend_k":0.15},{"shape":"sphere","center":[0,0.65,0.35],"radius":0.15,"op":"smooth_subtract","blend_k":0.08}]}"#);
        assert!(r_sdf.contains(r#""ok":true"#) && r_sdf.contains(r#""name":"OrganicBlob""#), "sdf={}", r_sdf);
        let id_sdf = extract_id(&r_sdf);

        // 10. v4.5.0 Smooth SDF Boolean with smooth_k fillet
        let r_sa = native_exec::execute_json_command(r#"{"cmd":"create_extrude_2d","name":"SmoothBase","polygon":[[-0.8,-0.8],[0.8,-0.8],[0.8,0.8],[-0.8,0.8]],"depth":1.2}"#);
        let r_sb = native_exec::execute_json_command(r#"{"cmd":"create_lathe","name":"SmoothPeg","profile":[[0.35,-0.8],[0.35,0.8]],"segments":12,"position":[0.3,0.2,0]}"#);
        let id_sa = extract_id(&r_sa);
        let id_sb = extract_id(&r_sb);
        let r_sbool = native_exec::execute_json_command(&format!(r#"{{"cmd":"boolean_op","target_id":{},"cutter_id":{},"op":"union","resolution":18,"smooth_k":0.12}}"#, id_sa, id_sb));
        assert!(r_sbool.contains(r#""ok":true"#) && r_sbool.contains(r#""smooth_k":0.120"#), "sbool={}", r_sbool);

        // 11. v4.5.0 Parent-Child Hierarchy + Cycle Protection + World Bounds Propagation
        let r_parent = native_exec::execute_json_command(r#"{"cmd":"create_mesh","name":"ParentRig","vertices":[[-0.5,-0.5,-0.5],[0.5,-0.5,-0.5],[0.5,0.5,-0.5],[-0.5,0.5,-0.5],[-0.5,-0.5,0.5],[0.5,-0.5,0.5],[0.5,0.5,0.5],[-0.5,0.5,0.5]],"faces":[[0,3,2,1],[4,5,6,7],[0,1,5,4],[2,3,7,6],[0,4,7,3],[1,2,6,5]],"position":[10.0,0.0,0.0]}"#);
        let id_parent = extract_id(&r_parent);
        let r_child = native_exec::execute_json_command(&format!(r#"{{"cmd":"create_mesh","name":"ChildPart","vertices":[[-0.5,-0.5,-0.5],[0.5,-0.5,-0.5],[0.5,0.5,-0.5],[-0.5,0.5,-0.5],[-0.5,-0.5,0.5],[0.5,-0.5,0.5],[0.5,0.5,0.5],[-0.5,0.5,0.5]],"faces":[[0,3,2,1],[4,5,6,7],[0,1,5,4],[2,3,7,6],[0,4,7,3],[1,2,6,5]],"position":[2.0,0.0,0.0],"parent_id":{}}}"#, id_parent));
        assert!(r_child.contains(r#""ok":true"#), "child={}", r_child);
        let id_child = extract_id(&r_child);
        let r_cyc = native_exec::execute_json_command(&format!(r#"{{"cmd":"set_parent","id":{},"parent_id":{}}}"#, id_parent, id_child));
        assert!(r_cyc.contains(r#""ok":false"#), "cycle should fail: {}", r_cyc);
        let r_bnd = native_exec::execute_json_command(&format!(r#"{{"cmd":"inspect_bounds","id":{}}}"#, id_child));
        assert!(r_bnd.contains(r#""ok":true"#) && r_bnd.contains(r#""center":[12.0000,"#), "bounds={}", r_bnd);
        let r_sbnd = native_exec::execute_json_command(r#"{"cmd":"inspect_bounds"}"#);
        assert!(r_sbnd.contains(r#""ok":true"#) && r_sbnd.contains(r#""scene_bounds""#), "scene_bounds={}", r_sbnd);

        // 12. v4.5.0 Auto-Frame Camera (frame_scene)
        let r_frame = native_exec::execute_json_command(&format!(r#"{{"cmd":"frame_scene","id":{},"yaw_deg":35,"pitch_deg":22,"padding":1.3}}"#, id_child));
        assert!(r_frame.contains(r#""ok":true"#) && r_frame.contains(r#""target":[12.0000,"#), "frame={}", r_frame);

        // 13. v4.5.0 Higher-Res Procedural UV Painting (256x256 + gradient/noise/line/rect/checker)
        let r_uv1 = native_exec::execute_json_command(&format!(r#"{{"cmd":"paint_uv","id":{},"op":"gradient","resolution":256,"color":[0.2,0.3,0.8],"color_b":[0.9,0.5,0.2],"vertical":true}}"#, id_sdf));
        assert!(r_uv1.contains(r#""ok":true"#) && r_uv1.contains(r#""width":256"#), "uv1={}", r_uv1);
        let r_uv2 = native_exec::execute_json_command(&format!(r#"{{"cmd":"paint_uv","id":{},"op":"noise","scale":10.0,"color":[0.1,0.1,0.1],"color_b":[0.8,0.8,0.8],"opacity":0.35}}"#, id_sdf));
        assert!(r_uv2.contains(r#""ok":true"#), "uv2={}", r_uv2);
        let r_uv3 = native_exec::execute_json_command(&format!(r#"{{"cmd":"paint_uv","id":{},"op":"line","uv0":[0.1,0.1],"uv1":[0.9,0.9],"radius":0.02,"color":[1.0,1.0,1.0]}}"#, id_sdf));
        assert!(r_uv3.contains(r#""ok":true"#), "uv3={}", r_uv3);
        let r_uv4 = native_exec::execute_json_command(&format!(r#"{{"cmd":"paint_uv","id":{},"op":"checker","cells":8,"color":[0.9,0.9,0.9],"color_b":[0.1,0.1,0.1],"opacity":0.25}}"#, id_sdf));
        assert!(r_uv4.contains(r#""ok":true"#), "uv4={}", r_uv4);

        // 14. v4.6.0 Movable & Animatable Camera + Light Objects + Camera POV Render
        let r_newcam = native_exec::execute_json_command(r#"{"cmd":"add_camera","name":"HeroCam","position":[0,2,6],"look_at":[0,0,0],"fov_deg":40,"set_active":true}"#);
        assert!(r_newcam.contains(r#""ok":true"#) && r_newcam.contains(r#""name":"HeroCam""#), "newcam={}", r_newcam);
        let id_cam = extract_id(&r_newcam);

        // Keyframe Camera movement from frame 1 to frame 30
        assert!(run_action("anim_key_insert").contains("Key"));
        forgemesh_set_frame(30.0);
        forgemesh_set_transform(id_cam, 4.0, 3.0, 5.0, -20.0, 38.0, 0.0, 1.0, 1.0, 1.0);
        assert!(run_action("anim_key_insert").contains("Key"));

        // Add movable Light object & animate it
        let r_newlight = native_exec::execute_json_command(r#"{"cmd":"add_light","name":"HeroLight","kind":"point","position":[2,4,2],"color":[1.0,0.8,0.6],"intensity":3.2}"#);
        assert!(r_newlight.contains(r#""ok":true"#) && r_newlight.contains(r#""kind":"light_point""#), "newlight={}", r_newlight);
        let id_light = extract_id(&r_newlight);
        forgemesh_set_frame(1.0);
        assert!(run_action("anim_key_insert").contains("Key"));
        forgemesh_set_frame(30.0);
        forgemesh_set_transform(id_light, -3.0, 5.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
        assert!(run_action("anim_key_insert").contains("Key"));

        // Scrub to frame 15 and confirm Camera & Light interpolated and synced to scene.lighting
        forgemesh_set_frame(15.0);
        {
            let st_guard = state().lock().unwrap();
            let cam_obj = st_guard.scene.objects.iter().find(|o| o.id == id_cam).unwrap();
            assert!(cam_obj.transform.position.x > 1.0 && cam_obj.transform.position.x < 3.0, "cam interp x={}", cam_obj.transform.position.x);
            let li_obj = st_guard.scene.objects.iter().find(|o| o.id == id_light).unwrap();
            assert!(li_obj.transform.position.x < 1.0 && li_obj.transform.position.x > -2.0, "light interp x={}", li_obj.transform.position.x);
        }

        // Toggle Camera POV mode & render from active Camera POV
        let r_pov = native_exec::execute_json_command(&format!(r#"{{"cmd":"set_camera_pov","enabled":true,"camera_id":{}}}"#, id_cam));
        assert!(r_pov.contains(r#""ok":true"#) && r_pov.contains(r#""camera_pov":true"#), "pov={}", r_pov);
        let snap_msg = run_action("render_snap");
        assert!(snap_msg.contains("HeroCam"), "snap should render via HeroCam: {}", snap_msg);
        let r_pov_off = native_exec::execute_json_command(r#"{"cmd":"set_camera_pov","enabled":false}"#);
        assert!(r_pov_off.contains(r#""camera_pov":false"#), "pov_off={}", r_pov_off);

        // 15. v4.7.0 Custom Image Texture + Native .fmproj Full-Scene Save/Reload
        // 2x2 RGB pixels (12 bytes -> base64 "/wAAAP8AAAD/AP//")
        let r_tex = native_exec::execute_json_command(&format!(
            r#"{{"cmd":"set_texture_image","id":{},"width":2,"height":2,"rgb_b64":"/wAAAP8AAAD/AP//"}}"#,
            id_sdf
        ));
        assert!(r_tex.contains(r#""ok":true"#) && r_tex.contains(r#""has_texture":true"#), "tex={}", r_tex);
        {
            let st_guard = state().lock().unwrap();
            assert!(st_guard.last_atlas_w >= 2 && st_guard.last_atlas_h >= 2, "atlas built");
            assert_eq!(st_guard.last_vertex_buf.len() % 14, 0, "14-float PBR stride");
        }
        let save_msg = run_action("save_project");
        assert!(save_msg.contains("Saved Project"), "save_msg={}", save_msg);
        let saved_bytes = {
            let st_guard = state().lock().unwrap();
            st_guard.last_export_buf.clone()
        };
        let obj_count_before = {
            let st_guard = state().lock().unwrap();
            st_guard.scene.objects.len()
        };
        // Reset scene and reload .fmproj via forgemesh_import_model
        let _ = run_action("new_default_cube");
        let load_msg = unsafe {
            let fn_c = CString::new("roundtrip.fmproj").unwrap();
            let ptr = forgemesh_import_model(fn_c.as_ptr(), saved_bytes.as_ptr(), saved_bytes.len(), 0);
            let s = CStr::from_ptr(ptr).to_str().unwrap().to_string();
            forgemesh_free_string(ptr);
            s
        };
        assert!(load_msg.contains("Loaded Project"), "load_msg={}", load_msg);
        {
            let st_guard = state().lock().unwrap();
            assert_eq!(st_guard.scene.objects.len(), obj_count_before, "all objects preserved across .fmproj quit/reload");
            let restored = st_guard.scene.objects.iter().find(|o| o.id == id_sdf).unwrap();
            assert!(restored.has_custom_texture, "custom texture preserved across .fmproj reload");
        }
    }
}
