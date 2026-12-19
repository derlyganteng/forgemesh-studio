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
                    // Head to collar
                    gizmo.extend_from_slice(&[h.x, h.y, h.z, r, g, b, a.x, a.y, a.z, r, g, b]);
                    // Collar ring
                    gizmo.extend_from_slice(&[a.x, a.y, a.z, r, g, b, b_pt.x, b_pt.y, b_pt.z, r, g, b]);
                    // Collar to tail tip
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
        let vp = self.camera.view_proj(aspect.max(0.1));
        let x = vp.m[0][0] * p.x + vp.m[1][0] * p.y + vp.m[2][0] * p.z + vp.m[3][0];
        let y = vp.m[0][1] * p.x + vp.m[1][1] * p.y + vp.m[2][1] * p.z + vp.m[3][1];
        let z = vp.m[0][2] * p.x + vp.m[1][2] * p.y + vp.m[2][2] * p.z + vp.m[3][2];
        let w = vp.m[0][3] * p.x + vp.m[1][3] * p.y + vp.m[2][3] * p.z + vp.m[3][3];
        if w <= 1e-4 { return None; }
        Some((x / w, y / w, z / w))
    }

    fn hit_test_gizmo_axis(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> Option<u8> {
        let c = self.gizmo_origin(None)?;
        let len = (self.camera.distance * 0.24).clamp(0.8, 2.6);
        let (cx, cy, _) = self.project_to_ndc(c, aspect)?;
        let dirs = [Vec3::X, Vec3::Y, Vec3::Z];
        let mut best: Option<(u8, f32)> = None;
        for (idx, d) in dirs.iter().enumerate() {
            if let Some((ex, ey, _)) = self.project_to_ndc(c + *d * len, aspect) {
                let dist = point_to_segment_dist_2d(ndc_x, ndc_y, cx, cy, ex, ey);
                if dist < 0.085 && best.map(|b| dist < b.1).unwrap_or(true) {
                    best = Some((idx as u8, dist));
                }
            }
        }
        best.map(|b| b.0)
    }

    fn screen_ray(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> (Vec3, Vec3) {
        let eye = self.camera.eye();
        let fwd = (self.camera.target - eye).normalize();
        let right = fwd.cross(Vec3::Y).normalize();
        let up = right.cross(fwd).normalize();
        let half_h = (self.camera.fov_deg.to_radians() * 0.5).tan();
        let half_w = half_h * aspect.max(0.1);
        let dir = (fwd + right * (ndc_x * half_w) + up * (ndc_y * half_h)).normalize();
        (eye, dir)
    }

    fn raycast_scene_face(&self, origin: Vec3, dir: Vec3) -> Option<(u64, usize, Vec3, f32)> {
        let mut best: Option<(u64, usize, Vec3, f32)> = None;
        for obj in &self.scene.objects {
            if !obj.visible { continue; }
            let wm = obj.world_mesh(None);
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
        let wm = obj.world_mesh(None);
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
        let wm = obj.world_mesh(None);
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
    app.camera.yaw_deg = (app.camera.yaw_deg + dx_deg) % 360.0;
    app.camera.pitch_deg = (app.camera.pitch_deg + dy_deg).clamp(-85.0, 85.0);
    app.camera.distance = (app.camera.distance + zoom_delta).clamp(1.1, 45.0);
}

#[no_mangle]
pub extern "C" fn forgemesh_pan(dx: f32, dy: f32) {
    let mut app = state().lock().unwrap();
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
    if !app.anim_playing { return 0; }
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
    let obj_keys: Vec<String> = app
        .scene
        .selected()
        .map(|o| o.anim_track.keyframe_frames().into_iter().map(|f| f.to_string()).collect())
        .unwrap_or_default();
    let cam_keys: Vec<String> = tl.camera_track.keyframe_frames().into_iter().map(|f| f.to_string()).collect();
    let total_tracks = app.scene.objects.iter().filter(|o| !o.anim_track.keyframes.is_empty()).count();
    let json = format!(
        r#"{{"frame":{:.1},"start":{},"end":{},"fps":{:.0},"playing":{},"auto_key":{},"onion_skin":{},"cam_track":{},"easing":"{}","animated_objects":{},"obj_keys":[{}],"cam_keys":[{}]}}"#,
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
        obj_keys.join(","),
        cam_keys.join(","),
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
            let wm = obj.world_mesh(None);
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

    // 1. Axis-Constrained & Free Transform Tools (Move / Rotate / Scale)
    if matches!(tool.as_str(), "move" | "rotate" | "scale") {
        if phase == 0 {
            if let Some(axis) = app.hit_test_gizmo_axis(ndc_x, ndc_y, aspect) {
                app.gizmo_axis_lock = Some(axis);
                app.scene.push_undo(format!("Transform {} axis", tool));
                app.rebuild_buffers();
                return 1;
            }
            if let Some((hit_id, _, _, _)) = app.raycast_scene_face(orig, dir) {
                if app.scene.selected_id == Some(hit_id) {
                    app.gizmo_axis_lock = None;
                    app.scene.push_undo(format!("Transform {}", tool));
                    return 1;
                }
            }
            return 0;
        }
        if phase == 1 {
            let eye = app.camera.eye();
            let fwd = (app.camera.target - eye).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd).normalize();
            let world_drag = right * (dx_px * 0.0055) + up * (-dy_px * 0.0055);
            let axis_lock = app.gizmo_axis_lock;
            let constrained_delta = match axis_lock {
                Some(0) => Vec3::new(world_drag.dot(Vec3::X), 0.0, 0.0),
                Some(1) => Vec3::new(0.0, world_drag.dot(Vec3::Y), 0.0),
                Some(2) => Vec3::new(0.0, 0.0, world_drag.dot(Vec3::Z)),
                _ => world_drag,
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
                    match tool.as_str() {
                        "move" => {
                            for &vi in &target_verts {
                                if let Some(v) = obj.mesh.vertices.get_mut(vi) {
                                    *v += constrained_delta;
                                }
                            }
                        }
                        "scale" => {
                            let mut center = Vec3::ZERO;
                            for &vi in &target_verts {
                                if let Some(&v) = obj.mesh.vertices.get(vi) { center += v; }
                            }
                            if !target_verts.is_empty() {
                                center = center * (1.0 / target_verts.len() as f32);
                                let f = (1.0 + (dx_px - dy_px) * 0.004).clamp(0.2, 5.0);
                                for &vi in &target_verts {
                                    if let Some(v) = obj.mesh.vertices.get_mut(vi) {
                                        let d = *v - center;
                                        *v = center + match axis_lock {
                                            Some(0) => Vec3::new(d.x * f, d.y, d.z),
                                            Some(1) => Vec3::new(d.x, d.y * f, d.z),
                                            Some(2) => Vec3::new(d.x, d.y, d.z * f),
                                            _ => d * f,
                                        };
                                    }
                                }
                            }
                        }
                        _ => {}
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
                        match tool.as_str() {
                            "move" => {
                                obj.skeleton.bones[bi].rest_tail += constrained_delta;
                                obj.skeleton.auto_weight_mesh(&mut obj.mesh);
                            }
                            "rotate" => {
                                let deg = (dx_px - dy_px) * 0.55;
                                match axis_lock {
                                    Some(0) => obj.skeleton.bones[bi].local_rotation_deg.x += deg,
                                    Some(1) => obj.skeleton.bones[bi].local_rotation_deg.y += deg,
                                    Some(2) => obj.skeleton.bones[bi].local_rotation_deg.z += deg,
                                    _ => {
                                        obj.skeleton.bones[bi].local_rotation_deg.z += dx_px * 0.50;
                                        obj.skeleton.bones[bi].local_rotation_deg.x += dy_px * 0.50;
                                    }
                                }
                            }
                            _ => {}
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
                    match tool.as_str() {
                        "move" => obj.transform.position += constrained_delta,
                        "rotate" => {
                            let deg = (dx_px - dy_px) * 0.45;
                            match axis_lock {
                                Some(0) => obj.transform.rotation_deg.x += deg,
                                Some(1) => obj.transform.rotation_deg.y += deg,
                                Some(2) => obj.transform.rotation_deg.z += deg,
                                _ => {
                                    obj.transform.rotation_deg.y += dx_px * 0.45;
                                    obj.transform.rotation_deg.x += dy_px * 0.45;
                                }
                            }
                        }
                        "scale" => {
                            let f = (1.0 + (dx_px - dy_px) * 0.004).clamp(0.2, 5.0);
                            match axis_lock {
                                Some(0) => obj.transform.scale.x *= f,
                                Some(1) => obj.transform.scale.y *= f,
                                Some(2) => obj.transform.scale.z *= f,
                                _ => obj.transform.scale = obj.transform.scale * f,
                            }
                        }
                        _ => {}
                    }
                }
                app.rebuild_buffers();
            }
            return 1;
        }
        if phase == 2 {
            app.gizmo_axis_lock = None;
            app.auto_key_selected_if_enabled();
            app.rebuild_buffers();
            return 1;
        }
        return 1;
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

    // 2b. Rig Mode tap-to-select bone or tap-to-place/extrude bone in 3D
    if mode == "rig" && phase == 0 && (tool == "bone_select" || tool == "bone_place") {
        let vp = app.camera.view_proj(aspect);
        if tool == "bone_select" {
            let mut best_bi: Option<usize> = None;
            let mut best_d = 0.16f32;
            if let Some(obj) = app.scene.selected() {
                let m = obj.transform.matrix();
                let segs = obj.skeleton.posed_segments(None);
                for (bi, &(lh, lt)) in segs.iter().enumerate() {
                    let mid = m.transform_point((lh + lt) * 0.5);
                    let mvp = vp.m;
                    let cx = mvp[0][0]*mid.x + mvp[1][0]*mid.y + mvp[2][0]*mid.z + mvp[3][0];
                    let cy = mvp[0][1]*mid.x + mvp[1][1]*mid.y + mvp[2][1]*mid.z + mvp[3][1];
                    let cw = mvp[0][3]*mid.x + mvp[1][3]*mid.y + mvp[2][3]*mid.z + mvp[3][3];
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
            if let Some(bi) = best_bi {
                app.selected_bone = Some(bi);
                app.rebuild_buffers();
                return 1;
            }
        } else if tool == "bone_place" {
            // Intersect ray with camera-facing plane passing through object center
            let eye = app.camera.eye();
            let fwd = (app.camera.target - eye).normalize();
            let center = app.scene.selected().map(|o| o.transform.position).unwrap_or(Vec3::ZERO);
            let denom = dir.dot(fwd);
            if denom.abs() > 1e-4 {
                let t_hit = (center - orig).dot(fwd) / denom;
                if t_hit > 0.1 && t_hit < 50.0 {
                    let world_pt = orig + dir * t_hit;
                    app.scene.push_undo("Place Bone");
                    let cur_bi = app.selected_bone;
                    if let Some(obj) = app.scene.selected_mut() {
                        let local_pt = world_pt - obj.transform.position;
                        let new_idx = if obj.skeleton.bones.is_empty() {
                            let h = Vec3::new(local_pt.x, (local_pt.y - 0.5).max(-1.0), local_pt.z);
                            obj.skeleton.add_bone("Root", None, h, local_pt)
                        } else {
                            let parent = cur_bi.unwrap_or(obj.skeleton.bones.len() - 1).min(obj.skeleton.bones.len() - 1);
                            let head = obj.skeleton.bones[parent].rest_tail;
                            let name = format!("Bone_{}", obj.skeleton.bones.len() + 1);
                            obj.skeleton.add_bone(name, Some(parent), head, local_pt)
                        };
                        obj.skeleton.auto_weight_mesh(&mut obj.mesh);
                        app.selected_bone = Some(new_idx);
                        app.rebuild_buffers();
                        return 1;
                    }
                }
            }
        }
    }

    // 3. Object / Animate Mode tap-to-select
    if (mode == "object" || mode == "animate") && tool == "select" && phase == 0 {
        if let Some((hit_id, _, _, _)) = app.raycast_scene_face(orig, dir) {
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
// __NEXT_CHUNK__