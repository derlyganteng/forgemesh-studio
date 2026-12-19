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

use forgemesh_core::cad::{self, BooleanOp, Modifier};
use forgemesh_core::io;
use forgemesh_core::material;
use forgemesh_core::math::{Color, Vec3};
use forgemesh_core::poly_ops::{self, Axis};
use forgemesh_core::primitives;
use forgemesh_core::registry::{dispatch, EditorAction};
use forgemesh_core::render::{self, OrbitCamera, RenderOptions};
use forgemesh_core::scene::{EditMode, LightKind, Scene, SceneLighting};
use forgemesh_core::sculpt::{self, SculptBrush, SculptBrushKind};
use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::ffi::c_void;
use std::os::raw::c_char;
use crate::wgpu_renderer::WgpuRendererHost;
use std::slice;
use std::sync::{Mutex, OnceLock};

struct AppState {
    scene: Scene,
    camera: OrbitCamera,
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
    gizmo_axis_lock: Option<u8>, // Some(0)=X, Some(1)=Y, Some(2)=Z
    paint_color: Color,
    brush_radius: f32,
    symmetry_x: bool,
    anim_playing: bool,
    anim_time: f32,
    last_vertex_buf: Vec<f32>,
    last_wire_buf: Vec<f32>,
    last_sel_overlay_buf: Vec<f32>,
    last_edit_points_buf: Vec<f32>,
    last_gizmo_buf: Vec<f32>,
    last_export_buf: Vec<u8>,
    scene_generation: u64,
    wireframe_overlay: bool,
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

fn state() -> &'static Mutex<AppState> {
    APP.get_or_init(|| {
        let mut st = AppState {
            scene: Scene::new(),
            camera: default_blender_camera(),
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
            paint_color: Color::rgb(0.92, 0.94, 0.96),
            brush_radius: 0.48,
            symmetry_x: true,
            anim_playing: false,
            anim_time: 0.0,
            last_vertex_buf: Vec::new(),
            last_wire_buf: Vec::new(),
            last_sel_overlay_buf: Vec::new(),
            last_edit_points_buf: Vec::new(),
            last_gizmo_buf: Vec::new(),
            last_export_buf: Vec::new(),
            scene_generation: 0,
            wireframe_overlay: false,
        };
        st.reset_to_default_cube();
        Mutex::new(st)
    })
}

fn escape_json(s: &str) -> String {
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
        self.rebuild_buffers();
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

    fn gizmo_origin(&self, anim_t: Option<f32>) -> Option<Vec3> {
        let obj = self.scene.selected()?;
        if !obj.visible { return None; }
        if self.workspace_mode == "rig" && !obj.skeleton.bones.is_empty() {
            let bi = self.selected_bone.unwrap_or(0).min(obj.skeleton.bones.len() - 1);
            let segs = obj.skeleton.posed_segments(None);
            if let Some(&(h, tl)) = segs.get(bi) {
                let m = obj.transform.matrix();
                return Some(if self.active_tool == "move" { m.transform_point(tl) } else { m.transform_point(h) });
            }
        }
        let wm = obj.world_mesh(anim_t);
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

    fn rebuild_buffers(&mut self) {
        self.prune_sub_selection();
        let t = if self.anim_playing { Some(self.anim_time) } else { None };
        let is_edit = self.workspace_mode == "edit";

        // 1. 12-float PBR vertex buffer
        self.last_vertex_buf = self.scene.build_gl_pbr_vertex_buffer(t, is_edit, &self.selected_faces, self.uv_checker);

        // 2. Full wireframe buffer
        let mut wire = Vec::new();
        for obj in &self.scene.objects {
            if !obj.visible { continue; }
            let wm = obj.world_mesh(t);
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
                let wm = obj.world_mesh(t);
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
                if !obj.visible || self.scene.selected_id == Some(obj.id) || !self.scene.is_selected(obj.id) {
                    continue;
                }
                let wm = obj.world_mesh(t);
                for (a, b_idx) in wm.unique_edges() {
                    let va = wm.vertices[a];
                    let vb = wm.vertices[b_idx];
                    sel_ov.extend_from_slice(&[va.x, va.y, va.z, 1.0, 0.74, 0.28, vb.x, vb.y, vb.z, 1.0, 0.74, 0.28]);
                }
            }
        }
        // 3D Viewport Light Gizmos (diamonds + directional rays for active studio lights)
        let az = self.scene.lighting.sun_azimuth_deg.to_radians();
        let (sa, ca) = (az.sin(), az.cos());
        for light in &self.scene.lighting.lights {
            if !light.enabled { continue; }
            let mut p = light.position;
            if light.kind == LightKind::Sun {
                let rx = p.x * ca - p.z * sa;
                let rz = p.x * sa + p.z * ca;
                p = Vec3::new(rx, p.y, rz);
            }
            let (r, g, b) = (
                (light.color[0] * 0.85 + 0.15).min(1.0),
                (light.color[1] * 0.85 + 0.15).min(1.0),
                (light.color[2] * 0.85 + 0.15).min(1.0),
            );
            let s = 0.22;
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
            if matches!(light.kind, LightKind::Sun | LightKind::Spot) {
                let dir = (Vec3::new(0.0, 0.3, 0.0) - p).normalize();
                let tip = p + dir * 0.95;
                sel_ov.extend_from_slice(&[p.x, p.y, p.z, r, g, b, tip.x, tip.y, tip.z, r, g, b]);
            }
        }
        self.last_sel_overlay_buf = sel_ov;
        self.last_edit_points_buf = edit_pts;

        // 4. 3D XYZ Transform Gizmo with arrowhead chevrons & active-axis yellow highlight
        let mut gizmo = Vec::new();
        if matches!(self.active_tool.as_str(), "move" | "rotate" | "scale") {
            if let Some(c) = self.gizmo_origin(t) {
                let len = (self.camera.distance * 0.24).clamp(0.8, 2.6);
                let tip = len * 0.16;
                let axes: [(Vec3, Vec3, (f32, f32, f32), u8); 3] = [
                    (Vec3::X, Vec3::Y, (0.96, 0.28, 0.30), 0),
                    (Vec3::Y, Vec3::X, (0.28, 0.90, 0.44), 1),
                    (Vec3::Z, Vec3::Y, (0.28, 0.58, 0.98), 2),
                ];
                for (dir, perp, base_col, axis_id) in axes {
                    let (r, g, b) = if self.gizmo_axis_lock == Some(axis_id) {
                        (1.0, 0.92, 0.24)
                    } else {
                        base_col
                    };
                    let end = c + dir * len;
                    let perp2 = dir.cross(perp).normalize();
                    gizmo.extend_from_slice(&[c.x, c.y, c.z, r, g, b, end.x, end.y, end.z, r, g, b]);
                    for side in [perp, -perp, perp2, -perp2] {
                        let back = end - dir * tip + side * (tip * 0.55);
                        gizmo.extend_from_slice(&[end.x, end.y, end.z, r, g, b, back.x, back.y, back.z, r, g, b]);
                    }
                }
            }
        }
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
// __NEXT_CHUNK__