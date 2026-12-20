//! Native Blender-level JSON command executor for ForgeMesh Studio (v4.0).
//! Exposes direct pure-Rust mesh creation (no OBJ round-trip), procedural Lathe/Sweep/2D-Extrude,
//! CSG Booleans, non-destructive Modifier Stack, exact bmesh-style face/element editing,
//! procedural PBR shaders, 3D world-space sculpting, exact camera control, UV painting, and voxels.

use crate::mini_json::JsonVal;
use crate::{escape_json, state, AppState};
use forgemesh_core::cad::{self, BooleanOp, SdfCombineOp, SdfPrimitive, SdfShape};
use forgemesh_core::material::ProceduralShader;
use forgemesh_core::math::{Color, Vec2, Vec3};
use forgemesh_core::mesh::Mesh;
use forgemesh_core::poly_ops::{self, Axis};
use forgemesh_core::scene::{look_at_euler_deg, LightKind, ModifierEntry, ModifierKind, ObjectKind};
use forgemesh_core::sculpt::{self, SculptBrush, SculptBrushKind};
use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

fn ok_json(body: String) -> String {
    format!("{{\"ok\":true,{}}}", body)
}

fn err_json(msg: &str) -> String {
    format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(msg))
}

fn parse_shader(name: &str) -> Option<ProceduralShader> {
    match name.trim().to_ascii_lowercase().as_str() {
        "solid" => Some(ProceduralShader::Solid),
        "checker" => Some(ProceduralShader::Checker),
        "brick" => Some(ProceduralShader::Brick),
        "marble" => Some(ProceduralShader::Marble),
        "wood" => Some(ProceduralShader::Wood),
        "carbon" => Some(ProceduralShader::Carbon),
        _ => None,
    }
}

fn parse_axis(v: &JsonVal) -> u8 {
    if let Some(s) = v.as_str() {
        match s.trim().to_ascii_lowercase().as_str() {
            "y" | "1" => 1,
            "z" | "2" => 2,
            _ => 0,
        }
    } else {
        v.as_usize().unwrap_or(0).min(2) as u8
    }
}

fn apply_common_props(obj: &mut forgemesh_core::scene::SceneObject, req: &JsonVal) {
    if let Some(p) = req.get_vec3("position") {
        obj.transform.position = Vec3::new(p[0], p[1], p[2]);
    }
    if let Some(r) = req.get_vec3("rotation") {
        obj.transform.rotation_deg = Vec3::new(r[0], r[1], r[2]);
    }
    if let Some(s) = req.get_vec3("scale") {
        obj.transform.scale = Vec3::new(s[0], s[1], s[2]);
    }
    if let Some(c) = req.get_vec3("color") {
        obj.material.base_color = Color::rgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0));
    }
    if let Some(m) = req.get_f32("metallic") {
        obj.material.metallic = m.clamp(0.0, 1.0);
    }
    if let Some(r) = req.get_f32("roughness") {
        obj.material.roughness = r.clamp(0.04, 1.0);
    }
    if let Some(e) = req.get_vec3("emissive") {
        obj.material.emissive = Color::rgb(e[0].clamp(0.0, 4.0), e[1].clamp(0.0, 4.0), e[2].clamp(0.0, 4.0));
    }
    if let Some(sh) = req.get_str("shader").and_then(parse_shader) {
        obj.material.shader = sh;
    }
    if let Some(sc) = req.get_f32("shader_scale") {
        obj.material.shader_scale = sc.clamp(0.5, 24.0);
    }
    if let Some(sm) = req.get_bool("smooth_shaded") {
        obj.smooth_shaded = sm;
    }
    if let Some(la) = req.get_vec3("look_at") {
        let target = Vec3::new(la[0], la[1], la[2]);
        obj.transform.rotation_deg = look_at_euler_deg(obj.transform.position, target);
    }
    if let Some(fov) = req.get_f32("fov_deg") {
        obj.camera_fov_deg = fov.clamp(15.0, 120.0);
    }
    if let Some(inten) = req.get_f32("intensity") {
        obj.light_intensity = inten.clamp(0.0, 20.0);
    }
}

fn spawn_mesh_obj(st: &mut AppState, name: &str, mesh: Mesh, req: &JsonVal, undo_label: &str) -> String {
    if mesh.vertices.is_empty() || mesh.faces.is_empty() {
        return err_json("Generated mesh is empty (check input coordinates/profile)");
    }
    st.scene.push_undo(undo_label);
    let id = st.scene.add_object(name, mesh);
    let (nv, nf, nt) = if let Some(obj) = st.scene.objects.iter_mut().find(|o| o.id == id) {
        apply_common_props(obj, req);
        let st_m = obj.mesh.stats();
        (st_m.vertices, st_m.faces, st_m.triangles)
    } else {
        (0, 0, 0)
    };
    if let Some(pid) = req.get_u64("parent_id") {
        if pid > 0 {
            let _ = st.scene.set_parent(id, Some(pid));
        }
    }
    if st.ai_live_watch {
        st.scene.select_single(id);
        st.set_active_tool("move");
        st.start_spawn_pop_tween(id, 0.16);
    } else {
        st.rebuild_buffers();
    }
    ok_json(format!(
        "\"id\":{},\"name\":\"{}\",\"verts\":{},\"faces\":{},\"tris\":{}",
        id, escape_json(name), nv, nf, nt
    ))
}

fn find_target_id(st: &AppState, req: &JsonVal, key: &str) -> Option<u64> {
    req.get_u64(key).or(st.scene.selected_id)
}

fn parse_points_2d(val: &JsonVal) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    if let Some(arr) = val.as_arr() {
        for item in arr {
            if let Some(pt) = item.as_arr() {
                if pt.len() >= 2 {
                    if let (Some(a), Some(b)) = (pt[0].as_f32(), pt[1].as_f32()) {
                        out.push((a, b));
                    }
                }
            }
        }
    }
    out
}

fn parse_points_3d(val: &JsonVal) -> Vec<Vec3> {
    let mut out = Vec::new();
    if let Some(arr) = val.as_arr() {
        for item in arr {
            if let Some(pt) = item.as_arr() {
                if pt.len() >= 3 {
                    if let (Some(x), Some(y), Some(z)) = (pt[0].as_f32(), pt[1].as_f32(), pt[2].as_f32()) {
                        out.push(Vec3::new(x, y, z));
                    }
                }
            }
        }
    }
    out
}

fn parse_f32_vec(val: &JsonVal) -> Vec<f32> {
    let mut out = Vec::new();
    if let Some(arr) = val.as_arr() {
        for item in arr {
            if let Some(v) = item.as_f32() {
                out.push(v);
            }
        }
    }
    out
}

fn cmd_create_mesh(st: &mut AppState, req: &JsonVal) -> String {
    let name = req.get_str("name").unwrap_or("NativeMesh");
    let verts = match req.get("vertices") {
        Some(v) => parse_points_3d(v),
        None => return err_json("create_mesh requires 'vertices'"),
    };
    let mut faces = Vec::new();
    if let Some(farr) = req.get("faces").and_then(|v| v.as_arr()) {
        for f in farr {
            if let Some(idxs) = f.as_arr() {
                let mut face = Vec::with_capacity(idxs.len());
                let mut valid = true;
                for idx in idxs {
                    if let Some(i) = idx.as_usize() {
                        if i < verts.len() {
                            face.push(i);
                        } else {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid && face.len() >= 3 {
                    faces.push(face);
                }
            }
        }
    }
    if verts.len() < 3 || faces.is_empty() {
        return err_json("create_mesh needs >= 3 vertices and >= 1 valid face");
    }
    let mesh = Mesh::new(verts, faces);
    spawn_mesh_obj(st, name, mesh, req, "Native Create Mesh")
}

fn cmd_create_loft(st: &mut AppState, req: &JsonVal) -> String {
    let name = req.get_str("name").unwrap_or("LoftMesh");
    let mut rings = Vec::new();
    if let Some(rarr) = req.get("rings").and_then(|v| v.as_arr()) {
        for r in rarr {
            rings.push(parse_points_3d(r));
        }
    }
    if rings.len() < 2 {
        return err_json("create_loft requires >= 2 rings");
    }
    let cap_bottom = req.get_bool("cap_bottom").unwrap_or(true);
    let cap_top = req.get_bool("cap_top").unwrap_or(true);
    let closed_u = req.get_bool("closed_u").unwrap_or(true);
    let mesh = cad::parametric_loft(&rings, cap_bottom, cap_top, closed_u);
    spawn_mesh_obj(st, name, mesh, req, "Native Create Loft")
}

fn cmd_create_lathe(st: &mut AppState, req: &JsonVal) -> String {
    let name = req.get_str("name").unwrap_or("LatheMesh");
    let profile = match req.get("profile") {
        Some(v) => parse_points_2d(v),
        None => return err_json("create_lathe requires 'profile' [[r,y], ...]"),
    };
    if profile.len() < 2 {
        return err_json("create_lathe profile needs >= 2 points");
    }
    let segments = req.get_usize("segments").unwrap_or(24);
    let arc_deg = req.get_f32("arc_deg").unwrap_or(360.0);
    let cap_ends = req.get_bool("cap_ends").unwrap_or(true);
    let mesh = cad::parametric_lathe(&profile, segments, arc_deg, cap_ends);
    spawn_mesh_obj(st, name, mesh, req, "Native Create Lathe")
}

fn cmd_create_sweep(st: &mut AppState, req: &JsonVal) -> String {
    let name = req.get_str("name").unwrap_or("SweepMesh");
    let path = match req.get("path") {
        Some(v) => parse_points_3d(v),
        None => return err_json("create_sweep requires 'path' [[x,y,z], ...]"),
    };
    if path.len() < 2 {
        return err_json("create_sweep path needs >= 2 points");
    }
    let profile = if let Some(pv) = req.get("profile") {
        parse_points_2d(pv)
    } else {
        let radius = req.get_f32("radius").unwrap_or(0.15).max(0.005);
        let psegs = req.get_usize("profile_segments").unwrap_or(12).clamp(3, 64);
        let mut circ = Vec::with_capacity(psegs);
        for i in 0..psegs {
            let th = 2.0 * std::f32::consts::PI * (i as f32) / (psegs as f32);
            circ.push((radius * th.cos(), radius * th.sin()));
        }
        circ
    };
    let scales = req.get("scales").map(parse_f32_vec);
    let twists = req.get("twists_deg").map(parse_f32_vec);
    let smooth_subdivs = req.get_usize("smooth_subdivs").unwrap_or(0);
    let closed_path = req.get_bool("closed_path").unwrap_or(false);
    let cap_ends = req.get_bool("cap_ends").unwrap_or(true);

    let mesh = cad::parametric_sweep(
        &path,
        &profile,
        scales.as_deref(),
        twists.as_deref(),
        smooth_subdivs,
        closed_path,
        cap_ends,
    );
    spawn_mesh_obj(st, name, mesh, req, "Native Create Sweep")
}

fn cmd_create_extrude_2d(st: &mut AppState, req: &JsonVal) -> String {
    let name = req.get_str("name").unwrap_or("Extrude2D");
    let polygon = match req.get("polygon") {
        Some(v) => parse_points_2d(v),
        None => return err_json("create_extrude_2d requires 'polygon' [[x,z], ...]"),
    };
    if polygon.len() < 3 {
        return err_json("create_extrude_2d polygon needs >= 3 points");
    }
    let depth = req.get_f32("depth").unwrap_or(0.25);
    let bevel_size = req.get_f32("bevel_size").unwrap_or(0.0);
    let bevel_segments = req.get_usize("bevel_segments").unwrap_or(2);
    let mesh = cad::parametric_extrude_polygon(&polygon, depth, bevel_size, bevel_segments);
    spawn_mesh_obj(st, name, mesh, req, "Native Create Extrude 2D")
}

fn cmd_boolean_op(st: &mut AppState, req: &JsonVal) -> String {
    let target_id = match req.get_u64("target_id").or(st.scene.selected_id) {
        Some(id) => id,
        None => return err_json("boolean_op requires target_id"),
    };
    let cutter_id = match req.get_u64("cutter_id") {
        Some(id) => id,
        None => return err_json("boolean_op requires cutter_id"),
    };
    if target_id == cutter_id {
        return err_json("target_id and cutter_id must differ");
    }
    let op = match req.get_str("op").unwrap_or("subtract").to_ascii_lowercase().as_str() {
        "union" | "add" => BooleanOp::Union,
        "intersect" | "intersection" => BooleanOp::Intersect,
        _ => BooleanOp::Subtract,
    };
    let resolution = req.get_usize("resolution").unwrap_or(28).clamp(8, 64);
    let smooth_k = req.get_f32("smooth_k").unwrap_or(0.0).clamp(0.0, 2.0);
    let keep_cutter = req.get_bool("keep_cutter").unwrap_or(false);

    let (mesh_a, mat_a, smooth_a, base_name) = match st.scene.objects.iter().find(|o| o.id == target_id) {
        Some(o) => (st.scene.object_world_mesh(o, None), o.material.clone(), o.smooth_shaded, o.name.clone()),
        None => return err_json("target_id not found"),
    };
    let mesh_b = match st.scene.objects.iter().find(|o| o.id == cutter_id) {
        Some(o) => st.scene.object_world_mesh(o, None),
        None => return err_json("cutter_id not found"),
    };

    let result_mesh = cad::csg_boolean_smooth(&mesh_a, &mesh_b, op, resolution, smooth_k);
    if result_mesh.vertices.is_empty() || result_mesh.faces.is_empty() {
        return err_json("Boolean operation produced empty mesh (shapes may not overlap for intersect or fully subtracted)");
    }

    st.scene.push_undo("CSG Boolean");
    let stats = result_mesh.stats();
    let final_name = req.get_str("name").map(|s| s.to_string()).unwrap_or(base_name);

    if let Some(target) = st.scene.objects.iter_mut().find(|o| o.id == target_id) {
        target.mesh = result_mesh;
        target.name = final_name.clone();
        target.transform = forgemesh_core::scene::Transform::default();
        target.modifiers.clear();
        target.material = mat_a;
        target.smooth_shaded = smooth_a;
    }
    if !keep_cutter {
        st.scene.objects.retain(|o| o.id != cutter_id);
        st.scene.selected_ids.remove(&cutter_id);
    }
    st.scene.select_single(target_id);
    st.rebuild_buffers();

    ok_json(format!(
        "\"id\":{},\"name\":\"{}\",\"verts\":{},\"faces\":{},\"tris\":{},\"resolution\":{},\"smooth_k\":{:.3}",
        target_id, escape_json(&final_name), stats.vertices, stats.faces, stats.triangles, resolution, smooth_k
    ))
}

fn cmd_modifier(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let action = req.get_str("action").unwrap_or("add").to_ascii_lowercase();

    if action == "list" {
        let obj = match st.scene.objects.iter().find(|o| o.id == id) {
            Some(o) => o,
            None => return err_json("Object not found"),
        };
        let mut items = Vec::new();
        for (i, m) in obj.modifiers.iter().enumerate() {
            items.push(format!(
                "{{\"index\":{},\"label\":\"{}\",\"enabled\":{}}}",
                i, escape_json(&m.kind.label()), m.enabled
            ));
        }
        return ok_json(format!("\"id\":{},\"modifiers\":[{}]", id, items.join(",")));
    }

    st.scene.push_undo("Modifier Stack");
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };

    let msg: String = match action.as_str() {
        "add" => {
            let kind_str = req.get_str("kind").unwrap_or("subsurf").to_ascii_lowercase();
            let kind = match kind_str.as_str() {
                "mirror" => {
                    let ax = req.get("axis").map(parse_axis).unwrap_or(0);
                    ModifierKind::Mirror(ax)
                }
                "subsurf" | "subdivide" => {
                    let lvl = req.get_usize("levels").unwrap_or(1).clamp(1, 3) as u32;
                    ModifierKind::Subsurf(lvl)
                }
                "solidify" => {
                    let thick = req.get_f32("thickness").unwrap_or(0.08).clamp(0.002, 2.0);
                    ModifierKind::Solidify(thick)
                }
                "bevel" => {
                    let amt = req.get_f32("amount").unwrap_or(0.12).clamp(0.02, 0.45);
                    ModifierKind::Bevel(amt)
                }
                "array_linear" | "array" => {
                    let count = req.get_usize("count").unwrap_or(3).clamp(2, 32);
                    let step = req.get_f32("step").unwrap_or(1.5);
                    ModifierKind::ArrayLinear(count, step)
                }
                "array_radial" | "radial" => {
                    let count = req.get_usize("count").unwrap_or(6).clamp(2, 48);
                    let radius = req.get_f32("radius").unwrap_or(1.2);
                    ModifierKind::ArrayRadial(count, radius)
                }
                "twist" => {
                    let ang = req.get_f32("angle").unwrap_or(45.0);
                    ModifierKind::Twist(ang)
                }
                "taper" => {
                    let fac = req.get_f32("factor").unwrap_or(0.35);
                    ModifierKind::Taper(fac)
                }
                "bend" => {
                    let ang = req.get_f32("angle").unwrap_or(35.0);
                    ModifierKind::Bend(ang)
                }
                other => return err_json(&format!("Unknown modifier kind '{}'", other)),
            };
            let label = kind.label();
            obj.modifiers.push(ModifierEntry { kind, enabled: true });
            format!("Added {}", label)
        }
        "apply" => {
            let baked = obj.evaluated_mesh();
            obj.mesh = baked;
            obj.modifiers.clear();
            "Applied all modifiers to base mesh".into()
        }
        "remove" => {
            if let Some(idx) = req.get_usize("index") {
                if idx < obj.modifiers.len() {
                    let rem = obj.modifiers.remove(idx);
                    format!("Removed {}", rem.kind.label())
                } else {
                    return err_json("Modifier index out of range");
                }
            } else if let Some(rem) = obj.modifiers.pop() {
                format!("Removed {}", rem.kind.label())
            } else {
                "No modifiers to remove".into()
            }
        }
        "toggle" => {
            let idx = req.get_usize("index").unwrap_or(obj.modifiers.len().saturating_sub(1));
            if idx < obj.modifiers.len() {
                obj.modifiers[idx].enabled = !obj.modifiers[idx].enabled;
                format!("Toggled {} -> {}", obj.modifiers[idx].kind.label(), obj.modifiers[idx].enabled)
            } else {
                return err_json("Modifier index out of range");
            }
        }
        "clear" => {
            obj.modifiers.clear();
            "Cleared modifier stack".into()
        }
        other => return err_json(&format!("Unknown modifier action '{}'", other)),
    };

    let eval_stats = obj.evaluated_mesh().stats();
    let count = obj.modifiers.len();
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"message\":\"{}\",\"modifier_count\":{},\"eval_verts\":{},\"eval_faces\":{},\"eval_tris\":{}",
        id, escape_json(&msg), count, eval_stats.vertices, eval_stats.faces, eval_stats.triangles
    ))
}

fn cmd_set_material_ex(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    apply_common_props(obj, req);
    let sh_name = obj.material.shader.as_str().to_string();
    let smooth = obj.smooth_shaded;
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"shader\":\"{}\",\"smooth_shaded\":{}",
        id, escape_json(&sh_name), smooth
    ))
}

fn select_faces_by_filter(mesh: &Mesh, req: &JsonVal) -> Vec<usize> {
    if let Some(arr) = req.get("face_indices").and_then(|v| v.as_arr()) {
        let mut out = Vec::new();
        for v in arr {
            if let Some(i) = v.as_usize() {
                if i < mesh.faces.len() {
                    out.push(i);
                }
            }
        }
        return out;
    }
    let sel = req.get_str("select_by").unwrap_or("all").to_ascii_lowercase();
    let dot_thresh = req.get_f32("normal_dot").unwrap_or(0.5);
    match sel.as_str() {
        "all" => (0..mesh.faces.len()).collect(),
        "top" => (0..mesh.faces.len()).filter(|&i| mesh.face_normal(i).y >= dot_thresh).collect(),
        "bottom" => (0..mesh.faces.len()).filter(|&i| mesh.face_normal(i).y <= -dot_thresh).collect(),
        "front" => (0..mesh.faces.len()).filter(|&i| mesh.face_normal(i).z >= dot_thresh).collect(),
        "back" => (0..mesh.faces.len()).filter(|&i| mesh.face_normal(i).z <= -dot_thresh).collect(),
        "right" => (0..mesh.faces.len()).filter(|&i| mesh.face_normal(i).x >= dot_thresh).collect(),
        "left" => (0..mesh.faces.len()).filter(|&i| mesh.face_normal(i).x <= -dot_thresh).collect(),
        "normal" => {
            let n = req.get_vec3("normal").map(|v| Vec3::new(v[0], v[1], v[2]).normalize()).unwrap_or(Vec3::Y);
            (0..mesh.faces.len()).filter(|&i| mesh.face_normal(i).dot(n) >= dot_thresh).collect()
        }
        "box" => {
            let bmin = req.get_vec3("box_min").unwrap_or([-1e9, -1e9, -1e9]);
            let bmax = req.get_vec3("box_max").unwrap_or([1e9, 1e9, 1e9]);
            (0..mesh.faces.len())
                .filter(|&i| {
                    let c = mesh.face_center(i);
                    c.x >= bmin[0] && c.x <= bmax[0]
                        && c.y >= bmin[1] && c.y <= bmax[1]
                        && c.z >= bmin[2] && c.z <= bmax[2]
                })
                .collect()
        }
        _ => (0..mesh.faces.len()).collect(),
    }
}

fn cmd_edit_elements(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let op = req.get_str("op").unwrap_or("").to_ascii_lowercase();
    if op.is_empty() {
        return err_json("edit_elements requires 'op'");
    }

    if op == "duplicate" {
        let clone_src = match st.scene.objects.iter().find(|o| o.id == id) {
            Some(o) => o.clone(),
            None => return err_json("Object not found"),
        };
        st.scene.push_undo("Duplicate Object");
        let new_name = req.get_str("name").map(|s| s.to_string()).unwrap_or_else(|| format!("{}_Copy", clone_src.name));
        let new_id = st.scene.add_object(&new_name, clone_src.mesh.clone());
        if let Some(dst) = st.scene.objects.iter_mut().find(|o| o.id == new_id) {
            dst.transform = clone_src.transform;
            dst.material = clone_src.material;
            dst.modifiers = clone_src.modifiers;
            dst.smooth_shaded = clone_src.smooth_shaded;
            if let Some(d) = req.get_vec3("delta") {
                dst.transform.position += Vec3::new(d[0], d[1], d[2]);
            }
            apply_common_props(dst, req);
        }
        st.rebuild_buffers();
        return ok_json(format!("\"id\":{},\"name\":\"{}\"", new_id, escape_json(&new_name)));
    }

    if op == "merge_with" {
        let other_id = match req.get_u64("other_id") {
            Some(v) => v,
            None => return err_json("merge_with requires 'other_id'"),
        };
        if other_id == id {
            return err_json("Cannot merge object with itself");
        }
        let a_mesh = match st.scene.objects.iter().find(|o| o.id == id) {
            Some(o) => st.scene.object_world_mesh(o, None),
            None => return err_json("Target object not found"),
        };
        let b_mesh = match st.scene.objects.iter().find(|o| o.id == other_id) {
            Some(o) => st.scene.object_world_mesh(o, None),
            None => return err_json("other_id not found"),
        };
        st.scene.push_undo("Merge Objects");
        let merged = poly_ops::merge(&a_mesh, &b_mesh);
        let stats = merged.stats();
        if let Some(dst) = st.scene.objects.iter_mut().find(|o| o.id == id) {
            dst.mesh = merged;
            dst.transform = forgemesh_core::scene::Transform::default();
            dst.modifiers.clear();
        }
        st.scene.objects.retain(|o| o.id != other_id);
        st.scene.selected_ids.remove(&other_id);
        st.scene.select_single(id);
        st.rebuild_buffers();
        return ok_json(format!(
            "\"id\":{},\"verts\":{},\"faces\":{},\"tris\":{}",
            id, stats.vertices, stats.faces, stats.triangles
        ));
    }

    st.scene.push_undo(&format!("Edit {}", op));
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    let faces = select_faces_by_filter(&obj.mesh, req);
    let sel_count = faces.len();

    match op.as_str() {
        "extrude" => {
            let dist = req.get_f32("distance").unwrap_or(0.35);
            poly_ops::extrude_faces(&mut obj.mesh, &faces, dist);
        }
        "inset" => {
            let ratio = req.get_f32("ratio").unwrap_or(0.25);
            poly_ops::inset_faces(&mut obj.mesh, &faces, ratio);
        }
        "bevel" => {
            let amount = req.get_f32("amount").unwrap_or(0.15);
            poly_ops::bevel_faces(&mut obj.mesh, &faces, amount);
        }
        "translate" => {
            let d = req.get_vec3("delta").unwrap_or([0.0, 0.25, 0.0]);
            let delta = Vec3::new(d[0], d[1], d[2]);
            let mut vset = HashSet::new();
            for &fi in &faces {
                for &vi in &obj.mesh.faces[fi] {
                    vset.insert(vi);
                }
            }
            for vi in vset {
                obj.mesh.vertices[vi] += delta;
            }
        }
        "scale" => {
            let s = req.get_vec3("scale_xyz").unwrap_or([1.15, 1.15, 1.15]);
            let mut vset = HashSet::new();
            for &fi in &faces {
                for &vi in &obj.mesh.faces[fi] {
                    vset.insert(vi);
                }
            }
            if !vset.is_empty() {
                let mut c = Vec3::ZERO;
                for &vi in &vset { c += obj.mesh.vertices[vi]; }
                c = c / (vset.len() as f32);
                let sf = Vec3::new(s[0], s[1], s[2]);
                for vi in vset {
                    let p = obj.mesh.vertices[vi] - c;
                    obj.mesh.vertices[vi] = c + p * sf;
                }
            }
        }
        "rotate" => {
            let r = req.get_vec3("rot_deg").unwrap_or([0.0, 15.0, 0.0]);
            let mut vset = HashSet::new();
            for &fi in &faces {
                for &vi in &obj.mesh.faces[fi] {
                    vset.insert(vi);
                }
            }
            if !vset.is_empty() {
                let mut c = Vec3::ZERO;
                for &vi in &vset { c += obj.mesh.vertices[vi]; }
                c = c / (vset.len() as f32);
                let m = forgemesh_core::math::Mat4::from_euler_deg(Vec3::new(r[0], r[1], r[2]));
                for vi in vset {
                    let p = obj.mesh.vertices[vi] - c;
                    obj.mesh.vertices[vi] = c + m.transform_point(p);
                }
            }
        }
        "delete_faces" => {
            let fset: HashSet<usize> = faces.into_iter().collect();
            let mut kept = Vec::with_capacity(obj.mesh.faces.len());
            for (i, f) in obj.mesh.faces.iter().enumerate() {
                if !fset.contains(&i) {
                    kept.push(f.clone());
                }
            }
            obj.mesh.faces = kept;
        }
        "subdivide" => {
            let levels = req.get_usize("levels").unwrap_or(1).clamp(1, 3);
            obj.mesh = poly_ops::subdivide_catmull_clark(&obj.mesh, levels);
        }
        "poke" => {
            let offset = req.get_f32("distance").unwrap_or(0.08);
            poly_ops::poke_faces(&mut obj.mesh, offset);
        }
        "solidify" => {
            let thick = req.get_f32("thickness").unwrap_or(0.08);
            obj.mesh = poly_ops::solidify(&obj.mesh, thick);
        }
        "smooth" => {
            let iters = req.get_usize("levels").unwrap_or(2).clamp(1, 10);
            let fac = req.get_f32("factor").unwrap_or(0.45);
            poly_ops::laplacian_smooth(&mut obj.mesh, iters, fac);
        }
        "twist" => {
            let ang = req.get_f32("angle").unwrap_or(45.0);
            poly_ops::deform_twist(&mut obj.mesh, ang);
        }
        "taper" => {
            let fac = req.get_f32("factor").unwrap_or(0.35);
            poly_ops::deform_taper(&mut obj.mesh, fac);
        }
        "bend" => {
            let ang = req.get_f32("angle").unwrap_or(35.0);
            poly_ops::deform_bend(&mut obj.mesh, ang);
        }
        "flip_normals" => {
            for f in &mut obj.mesh.faces {
                f.reverse();
            }
        }
        "drop_to_floor" => {
            poly_ops::drop_to_floor(&mut obj.mesh);
        }
        "center_origin" => {
            poly_ops::center_origin(&mut obj.mesh);
        }
        "mirror" => {
            let ax = req.get("axis").map(parse_axis).unwrap_or(0);
            let axis = match ax { 1 => Axis::Y, 2 => Axis::Z, _ => Axis::X };
            obj.mesh = poly_ops::mirror_merge(&obj.mesh, axis);
        }
        other => return err_json(&format!("Unknown edit_elements op '{}'", other)),
    }

    obj.mesh.ensure_attributes();
    let stats = obj.mesh.stats();
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"op\":\"{}\",\"affected_faces\":{},\"verts\":{},\"faces\":{},\"tris\":{}",
        id, escape_json(&op), sel_count, stats.vertices, stats.faces, stats.triangles
    ))
}

fn cmd_sculpt_dab(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let center = match req.get_vec3("center") {
        Some(c) => Vec3::new(c[0], c[1], c[2]),
        None => return err_json("sculpt_dab requires 'center' [x,y,z]"),
    };
    let delta = req.get_vec3("delta").map(|d| Vec3::new(d[0], d[1], d[2])).unwrap_or(Vec3::ZERO);
    let radius = req.get_f32("radius").unwrap_or(0.45).max(0.02);
    let strength = req.get_f32("strength").unwrap_or(0.35).clamp(-2.0, 2.0);
    let sym_x = req.get_bool("sym_x").unwrap_or(false);
    let kind = match req.get_str("kind").unwrap_or("clay").to_ascii_lowercase().as_str() {
        "grab" => SculptBrushKind::Grab,
        "inflate" => SculptBrushKind::Inflate,
        "crease" | "pinch" => SculptBrushKind::Crease,
        "smooth" => SculptBrushKind::Smooth,
        "flatten" => SculptBrushKind::Flatten,
        _ => SculptBrushKind::Clay,
    };

    st.scene.push_undo("Sculpt Dab");
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    let invert = strength < 0.0;
    let brush = SculptBrush { kind, radius, strength: strength.abs(), symmetry_x: sym_x, invert };
    sculpt::apply_stroke(&mut obj.mesh, center, delta, brush);
    let stats = obj.mesh.stats();
    st.rebuild_buffers();
    ok_json(format!("\"id\":{},\"verts\":{},\"faces\":{}", id, stats.vertices, stats.faces))
}

fn cmd_set_camera_exact(st: &mut AppState, req: &JsonVal) -> String {
    if let Some(y) = req.get_f32("yaw_deg") {
        st.camera.yaw_deg = y;
    }
    if let Some(p) = req.get_f32("pitch_deg") {
        st.camera.pitch_deg = p.clamp(-88.0, 88.0);
    }
    if let Some(d) = req.get_f32("distance") {
        st.camera.distance = d.clamp(0.4, 80.0);
    }
    if let Some(t) = req.get_vec3("target") {
        st.camera.target = Vec3::new(t[0], t[1], t[2]);
    }
    if let Some(f) = req.get_f32("fov_deg") {
        st.camera.fov_deg = f.clamp(15.0, 110.0);
    }
    ok_json(format!(
        "\"yaw_deg\":{:.2},\"pitch_deg\":{:.2},\"distance\":{:.2},\"target\":[{:.3},{:.3},{:.3}]",
        st.camera.yaw_deg, st.camera.pitch_deg, st.camera.distance,
        st.camera.target.x, st.camera.target.y, st.camera.target.z
    ))
}

fn cmd_paint_uv(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let c = req.get_vec3("color").unwrap_or([1.0, 0.3, 0.2]);
    let color = Color::rgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0));
    let cb = req.get_vec3("color_b").unwrap_or([0.15, 0.15, 0.18]);
    let color_b = Color::rgb(cb[0].clamp(0.0, 1.0), cb[1].clamp(0.0, 1.0), cb[2].clamp(0.0, 1.0));
    let opacity = req.get_f32("opacity").unwrap_or(1.0).clamp(0.01, 1.0);
    let op = req.get_str("op").unwrap_or("circle").to_ascii_lowercase();

    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };

    if let Some(res) = req.get_usize("resolution") {
        obj.texture.resize(res, res);
    } else if req.get_usize("width").is_some() || req.get_usize("height").is_some() {
        let nw = req.get_usize("width").unwrap_or(obj.texture.width);
        let nh = req.get_usize("height").unwrap_or(obj.texture.height);
        obj.texture.resize(nw, nh);
    }

    match op.as_str() {
        "resize" => {
            if req.get_usize("resolution").is_none() && req.get_usize("width").is_none() && req.get_usize("height").is_none() {
                obj.texture.resize(256, 256);
            }
        }
        "fill" => {
            for px in &mut obj.texture.pixels {
                *px = px.lerp(color, opacity);
            }
        }
        "line" => {
            let p0 = req.get_vec2("uv0").unwrap_or([0.1, 0.5]);
            let p1 = req.get_vec2("uv1").unwrap_or([0.9, 0.5]);
            let radius = req.get_f32("radius").unwrap_or(0.03).clamp(0.004, 0.5);
            obj.texture.paint_uv_line(Vec2::new(p0[0], p0[1]), Vec2::new(p1[0], p1[1]), radius, color, opacity);
        }
        "rect" => {
            let mn = req.get_vec2("uv_min").unwrap_or([0.2, 0.2]);
            let mx = req.get_vec2("uv_max").unwrap_or([0.8, 0.8]);
            obj.texture.paint_uv_rect(Vec2::new(mn[0], mn[1]), Vec2::new(mx[0], mx[1]), color, opacity);
        }
        "gradient" => {
            let vertical = req.get_bool("vertical").unwrap_or(true);
            obj.texture.paint_uv_gradient(color, color_b, vertical, opacity);
        }
        "noise" => {
            let scale = req.get_f32("scale").unwrap_or(8.0).clamp(1.0, 64.0);
            obj.texture.paint_uv_noise(scale, color, color_b, opacity);
        }
        "checker" => {
            let cells = req.get_usize("cells").unwrap_or(8).clamp(2, 64);
            obj.texture.paint_uv_checker(cells, color, color_b, opacity);
        }
        _ => {
            let uv = req.get_vec2("uv").unwrap_or([0.5, 0.5]);
            let radius = req.get_f32("radius").unwrap_or(0.15).clamp(0.005, 1.0);
            obj.texture.paint_uv_circle(Vec2::new(uv[0], uv[1]), radius, color, opacity);
        }
    }
    if op == "clear" {
        obj.has_custom_texture = false;
        obj.texture = forgemesh_core::material::TextureCanvas::new(64, 64, Color::WHITE);
    } else {
        if obj.mesh.uvs.len() != obj.mesh.vertices.len() {
            obj.mesh.uv_unwrap_smart_box();
        }
        obj.has_custom_texture = true;
    }
    let (tw, th) = (obj.texture.width, obj.texture.height);
    let has_tex = obj.has_custom_texture;
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"op\":\"{}\",\"width\":{},\"height\":{},\"has_texture\":{}",
        id, escape_json(&op), tw, th, has_tex
    ))
}

fn cmd_set_texture_image(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let clear = req.get_bool("clear").unwrap_or(false);
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    if clear {
        obj.has_custom_texture = false;
        obj.texture = forgemesh_core::material::TextureCanvas::new(64, 64, Color::WHITE);
        st.rebuild_buffers();
        return ok_json(format!("\"id\":{},\"has_texture\":false", id));
    }
    let w = req.get_usize("width").unwrap_or(0);
    let h = req.get_usize("height").unwrap_or(0);
    let b64 = match req.get_str("rgb_b64") {
        Some(s) if !s.is_empty() => s,
        _ => return err_json("Missing 'rgb_b64' field"),
    };
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return err_json("Texture width/height must be between 1 and 512");
    }
    let bytes = forgemesh_core::io_import::decode_base64(b64);
    if bytes.len() < w * h * 3 {
        return err_json("Decoded RGB byte length does not match width * height * 3");
    }
    let canvas = forgemesh_core::material::TextureCanvas::from_rgb_bytes(w, h, &bytes);
    if obj.mesh.uvs.len() != obj.mesh.vertices.len() {
        obj.mesh.uv_unwrap_smart_box();
    }
    obj.texture = canvas;
    obj.has_custom_texture = true;
    // Set base color to white if it was very dark? Keep user color so tinting still works.
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"width\":{},\"height\":{},\"has_texture\":true",
        id, w, h
    ))
}

fn serialize_tex_settings_json(obj: &forgemesh_core::scene::SceneObject) -> String {
    let ts = &obj.tex_settings;
    let pinned_count = obj.mesh.pinned_uvs.iter().filter(|&&b| b).count();
    let seam_count = obj.mesh.uv_seams.len();
    format!(
        concat!(
            "\"id\":{},\"has_texture\":{},\"width\":{},\"height\":{},\"pinned_count\":{},\"seam_count\":{},",
            "\"wrap_mode\":\"{}\",\"offset\":[{:.3},{:.3}],\"rotation_deg\":{:.2},\"scale\":[{:.3},{:.3}],",
            "\"translation\":[{:.3},{:.3},{:.3}],\"mapping_enabled\":{},\"tiling\":[{:.3},{:.3}],\"seamless_tiling\":{},",
            "\"coord_mode\":\"{}\",",
            "\"projection\":\"{}\",\"interpolation\":\"{}\",\"color_space\":\"{}\",",
            "\"mipmap\":{},\"anisotropic\":{},\"filter_size\":{:.2},\"resolution\":{},\"bit_depth\":{},",
            "\"alpha_mode\":\"{}\",\"compression\":\"{}\",\"filtering\":\"{}\",",
            "\"location\":[{:.3},{:.3},{:.3}],\"rotation_xyz\":[{:.2},{:.2},{:.2}],\"transform_scale\":[{:.3},{:.3},{:.3}],",
            "\"pivot\":[{:.3},{:.3}],\"mapping_type\":\"{}\",\"transform_orientation\":\"{}\",",
            "\"active_channel\":\"{}\",\"base_color_strength\":{:.3},\"roughness_strength\":{:.3},\"metallic_strength\":{:.3},",
            "\"normal_strength\":{:.3},\"bump_strength\":{:.3},\"displacement_strength\":{:.3},\"alpha_strength\":{:.3},",
            "\"emission_strength\":{:.3},\"ao_strength\":{:.3},\"height_strength\":{:.3},\"specular_strength\":{:.3},",
            "\"image_name\":\"{}\",\"packed\":{},",
            "\"active_node\":\"{}\",\"node_scale\":{:.2},\"node_detail\":{:.2},\"node_distortion\":{:.2},",
            "\"preview_mode\":\"{}\",\"preview_resolution\":{},\"uv_overlay\":{}"
        ),
        obj.id, obj.has_custom_texture, obj.texture.width, obj.texture.height, pinned_count, seam_count,
        ts.wrap_mode.as_str(), ts.offset[0], ts.offset[1], ts.rotation_deg, ts.scale[0], ts.scale[1],
        ts.translation[0], ts.translation[1], ts.translation[2], ts.mapping_enabled, ts.tiling[0], ts.tiling[1], ts.seamless_tiling,
        ts.coord_mode.as_str(),
        ts.projection.as_str(), ts.interpolation.as_str(), ts.color_space.as_str(),
        ts.mipmap, ts.anisotropic, ts.filter_size, ts.resolution, ts.bit_depth,
        ts.alpha_mode.as_str(), ts.compression.as_str(), ts.filtering.as_str(),
        ts.location[0], ts.location[1], ts.location[2], ts.rotation_xyz[0], ts.rotation_xyz[1], ts.rotation_xyz[2],
        ts.transform_scale[0], ts.transform_scale[1], ts.transform_scale[2],
        ts.pivot[0], ts.pivot[1], ts.mapping_type.as_str(), ts.transform_orientation.as_str(),
        ts.active_channel.as_str(), ts.base_color_strength, ts.roughness_strength, ts.metallic_strength,
        ts.normal_strength, ts.bump_strength, ts.displacement_strength, ts.alpha_strength,
        ts.emission_strength, ts.ao_strength, ts.height_strength, ts.specular_strength,
        escape_json(&ts.image_name), ts.packed,
        ts.active_node.as_str(), ts.node_scale, ts.node_detail, ts.node_distortion,
        ts.preview_mode.as_str(), ts.preview_resolution, ts.uv_overlay
    )
}

fn cmd_texture_get_settings(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let obj = match st.scene.objects.iter().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    ok_json(serialize_tex_settings_json(obj))
}

fn cmd_texture_update(st: &mut AppState, req: &JsonVal) -> String {
    use forgemesh_core::material::*;
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    let ts = &mut obj.tex_settings;

    if let Some(s) = req.get_str("wrap_mode") { ts.wrap_mode = TextureWrapMode::from_str(s); }
    if let Some(v) = req.get_f32("offset_u") { ts.offset[0] = v.clamp(-10.0, 10.0); }
    if let Some(v) = req.get_f32("offset_v") { ts.offset[1] = v.clamp(-10.0, 10.0); }
    if let Some(v) = req.get_f32("rotation_deg") { ts.rotation_deg = v.clamp(-360.0, 360.0); }
    if let Some(v) = req.get_f32("scale_u") { ts.scale[0] = v.clamp(0.05, 32.0); }
    if let Some(v) = req.get_f32("scale_v") { ts.scale[1] = v.clamp(0.05, 32.0); }
    if let Some(v) = req.get_f32("tiling_u") { ts.tiling[0] = v.clamp(0.25, 32.0); }
    if let Some(v) = req.get_f32("tiling_v") { ts.tiling[1] = v.clamp(0.25, 32.0); }
    if let Some(v) = req.get_vec3("translation") { ts.translation = v; }
    if let Some(b) = req.get_bool("mapping_enabled") { ts.mapping_enabled = b; }
    if let Some(b) = req.get_bool("seamless_tiling") {
        ts.seamless_tiling = b;
        if b && obj.has_custom_texture {
            obj.texture.make_seamless();
        }
    }

    if let Some(s) = req.get_str("coord_mode") { ts.coord_mode = TextureCoordMode::from_str(s); }

    if let Some(s) = req.get_str("projection") { ts.projection = TextureProjection::from_str(s); }
    if let Some(s) = req.get_str("interpolation") { ts.interpolation = TextureInterpolation::from_str(s); }
    if let Some(s) = req.get_str("color_space") { ts.color_space = TextureColorSpace::from_str(s); }

    if let Some(b) = req.get_bool("mipmap") { ts.mipmap = b; }
    if let Some(v) = req.get_usize("anisotropic") { ts.anisotropic = (v as u32).clamp(1, 16); }
    if let Some(v) = req.get_f32("filter_size") { ts.filter_size = v.clamp(0.1, 4.0); }
    if let Some(v) = req.get_usize("resolution") {
        let r = (v as u32).clamp(32, 512);
        ts.resolution = r;
        if obj.has_custom_texture {
            obj.texture.resize(r as usize, r as usize);
        }
    }
    if let Some(v) = req.get_usize("bit_depth") {
        ts.bit_depth = match v { 16 => 16, 32 => 32, _ => 8 };
    }
    if let Some(s) = req.get_str("alpha_mode") { ts.alpha_mode = TextureAlphaMode::from_str(s); }
    if let Some(s) = req.get_str("compression") { ts.compression = TextureCompression::from_str(s); }
    if let Some(s) = req.get_str("filtering") { ts.filtering = TextureFilterMode::from_str(s); }

    if let Some(v) = req.get_vec3("location") { ts.location = v; }
    if let Some(v) = req.get_f32("loc_x") { ts.location[0] = v.clamp(-10.0, 10.0); }
    if let Some(v) = req.get_f32("loc_y") { ts.location[1] = v.clamp(-10.0, 10.0); }
    if let Some(v) = req.get_vec3("rotation_xyz") { ts.rotation_xyz = v; }
    if let Some(v) = req.get_f32("rot_z") { ts.rotation_xyz[2] = v.clamp(-360.0, 360.0); }
    if let Some(v) = req.get_vec3("transform_scale") { ts.transform_scale = [v[0].max(0.05), v[1].max(0.05), v[2].max(0.05)]; }
    if let Some(v) = req.get_f32("pivot_u") { ts.pivot[0] = v.clamp(0.0, 1.0); }
    if let Some(v) = req.get_f32("pivot_v") { ts.pivot[1] = v.clamp(0.0, 1.0); }
    if let Some(s) = req.get_str("mapping_type") { ts.mapping_type = TextureMappingType::from_str(s); }
    if let Some(s) = req.get_str("transform_orientation") { ts.transform_orientation = TextureOrientation::from_str(s); }

    if let Some(s) = req.get_str("active_channel") { ts.active_channel = TextureChannelSlot::from_str(s); }
    if let Some(v) = req.get_f32("base_color_strength") { ts.base_color_strength = v.clamp(0.0, 1.0); }
    if let Some(v) = req.get_f32("roughness_strength") { ts.roughness_strength = v.clamp(0.0, 1.0); }
    if let Some(v) = req.get_f32("metallic_strength") { ts.metallic_strength = v.clamp(0.0, 1.0); }
    if let Some(v) = req.get_f32("normal_strength") { ts.normal_strength = v.clamp(0.0, 2.0); }
    if let Some(v) = req.get_f32("bump_strength") { ts.bump_strength = v.clamp(0.0, 2.0); }
    if let Some(v) = req.get_f32("displacement_strength") { ts.displacement_strength = v.clamp(-1.0, 2.0); }
    if let Some(v) = req.get_f32("alpha_strength") { ts.alpha_strength = v.clamp(0.0, 1.0); }
    if let Some(v) = req.get_f32("emission_strength") { ts.emission_strength = v.clamp(0.0, 2.0); }
    if let Some(v) = req.get_f32("ao_strength") { ts.ao_strength = v.clamp(0.0, 1.0); }
    if let Some(v) = req.get_f32("height_strength") { ts.height_strength = v.clamp(0.0, 2.0); }
    if let Some(v) = req.get_f32("specular_strength") { ts.specular_strength = v.clamp(0.0, 1.0); }

    if let Some(s) = req.get_str("image_name") { ts.image_name = s.to_string(); }
    if let Some(b) = req.get_bool("packed") { ts.packed = b; }

    if let Some(v) = req.get_f32("node_scale") { ts.node_scale = v.clamp(1.0, 64.0); }
    if let Some(v) = req.get_f32("node_detail") { ts.node_detail = v.clamp(1.0, 6.0); }
    if let Some(v) = req.get_f32("node_distortion") { ts.node_distortion = v.clamp(0.0, 4.0); }

    if let Some(s) = req.get_str("preview_mode") { ts.preview_mode = TexturePreviewMode::from_str(s); }
    if let Some(v) = req.get_usize("preview_resolution") { ts.preview_resolution = (v as u32).clamp(64, 512); }
    if let Some(b) = req.get_bool("uv_overlay") { ts.uv_overlay = b; }

    let out = serialize_tex_settings_json(obj);
    st.rebuild_buffers();
    ok_json(out)
}

fn cmd_texture_node(st: &mut AppState, req: &JsonVal) -> String {
    use forgemesh_core::material::TextureNodeKind;
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let node_str = req.get_str("node").unwrap_or("noise");
    let node = TextureNodeKind::from_str(node_str);
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    let res = req.get_usize("resolution").unwrap_or(obj.tex_settings.resolution as usize).clamp(32, 512);
    if obj.texture.width != res || obj.texture.height != res {
        obj.texture.resize(res, res);
    }
    let scale = req.get_f32("scale").unwrap_or(obj.tex_settings.node_scale).clamp(1.0, 64.0);
    let detail = req.get_f32("detail").unwrap_or(obj.tex_settings.node_detail).clamp(1.0, 6.0);
    let dist = req.get_f32("distortion").unwrap_or(obj.tex_settings.node_distortion).clamp(0.0, 4.0);
    let ca = req.get_vec3("color_a").map(|c| Color::rgb(c[0], c[1], c[2])).unwrap_or(obj.material.base_color);
    let cb = req.get_vec3("color_b").map(|c| Color::rgb(c[0], c[1], c[2])).unwrap_or(Color::rgb(0.14, 0.16, 0.22));

    obj.texture.generate_node(node, scale, detail, dist, ca, cb);
    if obj.tex_settings.seamless_tiling {
        obj.texture.make_seamless();
    }
    if obj.mesh.uvs.len() != obj.mesh.vertices.len() {
        obj.mesh.uv_unwrap_smart_box();
    }
    obj.has_custom_texture = true;
    obj.tex_settings.active_node = node;
    obj.tex_settings.node_scale = scale;
    obj.tex_settings.node_detail = detail;
    obj.tex_settings.node_distortion = dist;
    obj.tex_settings.resolution = res as u32;
    obj.tex_settings.image_name = format!("Node_{}", node.as_str());
    let out = serialize_tex_settings_json(obj);
    st.rebuild_buffers();
    ok_json(out)
}

fn cmd_texture_image_op(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let op = req.get_str("op").unwrap_or("").to_ascii_lowercase();
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    match op.as_str() {
        "new" | "new_image" => {
            let res = req.get_usize("resolution").unwrap_or(256).clamp(32, 512);
            let fill = req.get_vec3("color").map(|c| Color::rgb(c[0], c[1], c[2])).unwrap_or(obj.material.base_color);
            obj.texture = forgemesh_core::material::TextureCanvas::new(res, res, fill);
            obj.has_custom_texture = true;
            obj.tex_settings.resolution = res as u32;
            obj.tex_settings.image_name = req.get_str("name").unwrap_or("NewImage").to_string();
        }
        "generate_uv_grid" | "generate" => {
            let res = req.get_usize("resolution").unwrap_or(obj.tex_settings.resolution as usize).clamp(32, 512);
            if obj.texture.width != res || obj.texture.height != res {
                obj.texture = forgemesh_core::material::TextureCanvas::new(res, res, Color::WHITE);
            }
            obj.texture.generate_test_image("uv_grid", Color::WHITE);
            obj.has_custom_texture = true;
            obj.tex_settings.image_name = "UV_Grid".to_string();
        }
        "generate_color_grid" => {
            let res = req.get_usize("resolution").unwrap_or(obj.tex_settings.resolution as usize).clamp(32, 512);
            if obj.texture.width != res || obj.texture.height != res {
                obj.texture = forgemesh_core::material::TextureCanvas::new(res, res, Color::WHITE);
            }
            obj.texture.generate_test_image("color_grid", Color::WHITE);
            obj.has_custom_texture = true;
            obj.tex_settings.image_name = "Color_Grid".to_string();
        }
        "resize" => {
            let res = req.get_usize("resolution").unwrap_or(256).clamp(32, 512);
            obj.texture.resize(res, res);
            obj.tex_settings.resolution = res as u32;
        }
        "flip_h" => { obj.texture.flip(true, false); obj.has_custom_texture = true; }
        "flip_v" => { obj.texture.flip(false, true); obj.has_custom_texture = true; }
        "rotate_cw" | "rotate" => { obj.texture.rotate_90(true); obj.has_custom_texture = true; }
        "rotate_ccw" => { obj.texture.rotate_90(false); obj.has_custom_texture = true; }
        "invert" | "invert_colors" => { obj.texture.invert_colors(); obj.has_custom_texture = true; }
        "convert_grayscale" => { obj.texture.convert_image("grayscale"); obj.has_custom_texture = true; }
        "convert_normal" => { obj.texture.convert_image("normal"); obj.has_custom_texture = true; }
        "convert_height" => { obj.texture.convert_image("height"); obj.has_custom_texture = true; }
        "convert_srgb_to_linear" => { obj.texture.convert_image("srgb_to_linear"); obj.has_custom_texture = true; }
        "convert_linear_to_srgb" => { obj.texture.convert_image("linear_to_srgb"); obj.has_custom_texture = true; }
        "make_seamless" => { obj.texture.make_seamless(); obj.tex_settings.seamless_tiling = true; obj.has_custom_texture = true; }
        "pack" => { obj.tex_settings.packed = true; }
        "unpack" => { obj.tex_settings.packed = false; }
        "export_rgb" => {
            let rgb = obj.texture.to_rgb_bytes();
            let b64 = forgemesh_core::io_import::encode_base64(&rgb);
            return ok_json(format!(
                "\"id\":{},\"width\":{},\"height\":{},\"image_name\":\"{}\",\"rgb_b64\":\"{}\"",
                id, obj.texture.width, obj.texture.height, escape_json(&obj.tex_settings.image_name), b64
            ));
        }
        other => return err_json(&format!("Unknown texture_image_op '{}'", other)),
    }
    let out = serialize_tex_settings_json(obj);
    st.rebuild_buffers();
    ok_json(out)
}

fn cmd_uv_edit(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let op = req.get_str("op").unwrap_or("").to_ascii_lowercase();
    st.scene.push_undo(&format!("UV {}", op));
    let (cam_right, cam_up) = {
        let dir = (st.camera.target - st.camera.eye()).normalize();
        let right = dir.cross(Vec3::Y).normalize();
        let up = right.cross(dir).normalize();
        (right, up)
    };
    let obj = match st.scene.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => o,
        None => return err_json("Object not found"),
    };
    let msg: String = match op.as_str() {
        "unwrap" => { obj.mesh.uv_unwrap(); "UV Unwrapped".into() }
        "smart_project" | "smart_uv" => { obj.mesh.uv_unwrap_smart_box(); "Smart UV Projected".into() }
        "cube_project" | "cube" => {
            let sz = req.get_f32("cube_size").unwrap_or(2.0);
            obj.mesh.uv_unwrap_cube(sz);
            "Cube UV Projected".into()
        }
        "cylinder_project" | "cylinder" => { obj.mesh.uv_unwrap_cylindrical(); "Cylinder UV Projected".into() }
        "sphere_project" | "sphere" => { obj.mesh.uv_unwrap_spherical(); "Sphere UV Projected".into() }
        "project_from_view" | "view" => { obj.mesh.uv_project_from_view(cam_right, cam_up); "Projected UV from View".into() }
        "pack_islands" | "pack" => { obj.mesh.uv_pack_islands(); "Packed UV Islands".into() }
        "average_islands_scale" | "avg_scale" => { obj.mesh.uv_average_islands_scale(); "Averaged Island Scale".into() }
        "minimize_stretch" | "relax" => {
            let iters = req.get_usize("iterations").unwrap_or(6);
            obj.mesh.uv_minimize_stretch(iters);
            "Minimized UV Stretch".into()
        }
        "pin" => {
            let n = obj.mesh.uv_pin(&[]);
            format!("Pinned {} UV vertices", n)
        }
        "unpin" => {
            let n = obj.mesh.uv_unpin();
            format!("Unpinned {} UV vertices", n)
        }
        "stitch" => {
            let thr = req.get_f32("threshold").unwrap_or(0.04);
            let n = obj.mesh.uv_stitch(thr);
            format!("Stitched {} UV pairs", n)
        }
        "mark_seam" | "seams" => {
            let angle = req.get_f32("angle_deg").unwrap_or(45.0);
            let n = obj.mesh.uv_mark_seam(&[], angle);
            format!("Marked {} UV seams (total {})", n, obj.mesh.uv_seams.len())
        }
        "clear_seam" | "clear_seams" => {
            let n = obj.mesh.uv_clear_seams();
            format!("Cleared {} UV seams", n)
        }
        "reset" => { obj.mesh.uv_reset(); "Reset UVs to unit quad".into() }
        "align_u" | "align_x" => { obj.mesh.uv_align("u"); "Aligned UVs (U)".into() }
        "align_v" | "align_y" => { obj.mesh.uv_align("v"); "Aligned UVs (V)".into() }
        "align" | "align_center" => { obj.mesh.uv_align("center"); "Aligned UVs (Center)".into() }
        "mirror_u" | "mirror" => { obj.mesh.uv_flip(true, false); "Mirrored UVs (U)".into() }
        "mirror_v" => { obj.mesh.uv_flip(false, true); "Mirrored UVs (V)".into() }
        other => return err_json(&format!("Unknown uv_edit op '{}'", other)),
    };
    let pinned_count = obj.mesh.pinned_uvs.iter().filter(|&&b| b).count();
    let seam_count = obj.mesh.uv_seams.len();
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"message\":\"{}\",\"pinned_count\":{},\"seam_count\":{}",
        id, escape_json(&msg), pinned_count, seam_count
    ))
}

fn cmd_voxel_ops(st: &mut AppState, req: &JsonVal) -> String {
    let op = req.get_str("op").unwrap_or("add").to_ascii_lowercase();
    let c = req.get_vec3("color").unwrap_or([0.85, 0.25, 0.25]);
    let color = Color::rgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0));
    let stud = req.get_bool("stud").unwrap_or(true);

    match op.as_str() {
        "add" => {
            let p = req.get_vec3("pos").unwrap_or([0.0, 0.0, 0.0]);
            st.scene.voxel_grid.set(p[0].round() as i32, p[1].round() as i32, p[2].round() as i32, color, stud);
        }
        "remove" => {
            let p = req.get_vec3("pos").unwrap_or([0.0, 0.0, 0.0]);
            st.scene.voxel_grid.remove(p[0].round() as i32, p[1].round() as i32, p[2].round() as i32);
        }
        "fill_box" => {
            let mn = req.get_vec3("min").unwrap_or([0.0, 0.0, 0.0]);
            let mx = req.get_vec3("max").unwrap_or([2.0, 0.0, 2.0]);
            let x0 = mn[0].round() as i32; let x1 = mx[0].round() as i32;
            let y0 = mn[1].round() as i32; let y1 = mx[1].round() as i32;
            let z0 = mn[2].round() as i32; let z1 = mx[2].round() as i32;
            for x in x0.min(x1)..=x0.max(x1) {
                for y in y0.min(y1)..=y0.max(y1) {
                    for z in z0.min(z1)..=z0.max(z1) {
                        st.scene.voxel_grid.set(x, y, z, color, stud);
                    }
                }
            }
        }
        "clear" => {
            st.scene.voxel_grid.cells.clear();
        }
        "rebuild" => {
            let mesh = st.scene.voxel_grid.to_mesh();
            let name = req.get_str("name").unwrap_or("VoxelBuild");
            return spawn_mesh_obj(st, name, mesh, req, "Rebuild Voxel Mesh");
        }
        other => return err_json(&format!("Unknown voxel_ops op '{}'", other)),
    }
    let count = st.scene.voxel_grid.cells.len();
    ok_json(format!("\"op\":\"{}\",\"voxel_count\":{}", escape_json(&op), count))
}

fn cmd_create_sdf_sculpt(st: &mut AppState, req: &JsonVal) -> String {
    let name = req.get_str("name").unwrap_or("SdfSculpt");
    let arr = match req.get("primitives").and_then(|v| v.as_arr()) {
        Some(a) if !a.is_empty() => a,
        _ => return err_json("create_sdf_sculpt requires non-empty 'primitives' array"),
    };
    let mut prims: Vec<SdfPrimitive> = Vec::with_capacity(arr.len());
    for item in arr {
        let shape_str = item.get_str("shape").unwrap_or("sphere").to_ascii_lowercase();
        let center_v = item.get_vec3("center").unwrap_or([0.0, 0.0, 0.0]);
        let center = Vec3::new(center_v[0], center_v[1], center_v[2]);
        let shape = match shape_str.as_str() {
            "ellipsoid" => {
                let r = item.get_vec3("radii").unwrap_or([0.5, 0.4, 0.5]);
                SdfShape::Ellipsoid { center, radii: Vec3::new(r[0], r[1], r[2]) }
            }
            "capsule" => {
                let av = item.get_vec3("a").unwrap_or([0.0, -0.4, 0.0]);
                let bv = item.get_vec3("b").unwrap_or([0.0, 0.4, 0.0]);
                let radius = item.get_f32("radius").unwrap_or(0.25);
                SdfShape::Capsule { a: Vec3::new(av[0], av[1], av[2]), b: Vec3::new(bv[0], bv[1], bv[2]), radius }
            }
            "round_box" | "box" => {
                let he = item.get_vec3("half_extents").unwrap_or([0.4, 0.4, 0.4]);
                let round = item.get_f32("round").unwrap_or(0.08);
                SdfShape::RoundBox { center, half_extents: Vec3::new(he[0], he[1], he[2]), round }
            }
            "torus" => {
                let major_r = item.get_f32("major_r").unwrap_or(0.45);
                let minor_r = item.get_f32("minor_r").unwrap_or(0.14);
                SdfShape::Torus { center, major_r, minor_r }
            }
            _ => {
                let radius = item.get_f32("radius").unwrap_or(0.5);
                SdfShape::Sphere { center, radius }
            }
        };
        let op = match item.get_str("op").unwrap_or("smooth_union").to_ascii_lowercase().as_str() {
            "union" | "add" => SdfCombineOp::Union,
            "subtract" | "diff" => SdfCombineOp::Subtract,
            "smooth_subtract" => SdfCombineOp::SmoothSubtract,
            "intersect" => SdfCombineOp::Intersect,
            "smooth_intersect" => SdfCombineOp::SmoothIntersect,
            _ => SdfCombineOp::SmoothUnion,
        };
        let blend_k = item.get_f32("blend_k").unwrap_or(0.18).clamp(0.0, 2.0);
        prims.push(SdfPrimitive { shape, op, blend_k });
    }
    let resolution = req.get_usize("resolution").unwrap_or(32).clamp(12, 64);
    let smooth_iters = req.get_usize("smooth_iters").unwrap_or(1).clamp(0, 5);
    let mesh = cad::parametric_sdf_sculpt(&prims, resolution, smooth_iters);
    if mesh.vertices.is_empty() || mesh.faces.is_empty() {
        return err_json("create_sdf_sculpt produced empty mesh (check primitive positions/radii)");
    }
    st.scene.push_undo("SDF Sculpt");
    let id = st.scene.add_object(name, mesh);
    let (nv, nf, nt) = if let Some(obj) = st.scene.objects.iter_mut().find(|o| o.id == id) {
        obj.smooth_shaded = true;
        apply_common_props(obj, req);
        let st_m = obj.mesh.stats();
        (st_m.vertices, st_m.faces, st_m.triangles)
    } else {
        (0, 0, 0)
    };
    if let Some(pid) = req.get_u64("parent_id") {
        if pid > 0 {
            let _ = st.scene.set_parent(id, Some(pid));
        }
    }
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"name\":\"{}\",\"verts\":{},\"faces\":{},\"tris\":{},\"resolution\":{}",
        id, escape_json(name), nv, nf, nt, resolution
    ))
}

fn cmd_inspect_bounds(st: &mut AppState, req: &JsonVal) -> String {
    st.finish_all_tweens();
    if let Some(id) = req.get_u64("id").filter(|&v| v > 0) {
        let obj = match st.scene.objects.iter().find(|o| o.id == id) {
            Some(o) => o,
            None => return err_json("Object not found"),
        };
        let (mn, mx) = match st.scene.object_world_bounds(obj, None) {
            Some(b) => b,
            None => (Vec3::ZERO, Vec3::ZERO),
        };
        let center = (mn + mx) * 0.5;
        let size = mx - mn;
        let stats = obj.evaluated_mesh().stats();
        let pid_json = obj.parent_id.map(|p| p.to_string()).unwrap_or_else(|| "null".into());
        let children: Vec<String> = st.scene.children_of(id).into_iter().map(|c| c.to_string()).collect();
        return ok_json(format!(
            "\"id\":{},\"name\":\"{}\",\"parent_id\":{},\"children_ids\":[{}],\"min\":[{:.4},{:.4},{:.4}],\"max\":[{:.4},{:.4},{:.4}],\"center\":[{:.4},{:.4},{:.4}],\"size\":[{:.4},{:.4},{:.4}],\"verts\":{},\"faces\":{},\"tris\":{},\"uv_res\":[{},{}]",
            obj.id, escape_json(&obj.name), pid_json, children.join(","),
            mn.x, mn.y, mn.z, mx.x, mx.y, mx.z,
            center.x, center.y, center.z, size.x, size.y, size.z,
            stats.vertices, stats.faces, stats.triangles,
            obj.texture.width, obj.texture.height
        ));
    }

    let (smn, smx) = st.scene.scene_world_bounds(None).unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let scenter = (smn + smx) * 0.5;
    let ssize = smx - smn;
    let mut items = Vec::new();
    for obj in &st.scene.objects {
        if !obj.visible { continue; }
        let (mn, mx) = st.scene.object_world_bounds(obj, None).unwrap_or((Vec3::ZERO, Vec3::ZERO));
        let c = (mn + mx) * 0.5;
        let sz = mx - mn;
        let pid_json = obj.parent_id.map(|p| p.to_string()).unwrap_or_else(|| "null".into());
        items.push(format!(
            "{{\"id\":{},\"name\":\"{}\",\"parent_id\":{},\"min\":[{:.4},{:.4},{:.4}],\"max\":[{:.4},{:.4},{:.4}],\"center\":[{:.4},{:.4},{:.4}],\"size\":[{:.4},{:.4},{:.4}]}}",
            obj.id, escape_json(&obj.name), pid_json,
            mn.x, mn.y, mn.z, mx.x, mx.y, mx.z,
            c.x, c.y, c.z, sz.x, sz.y, sz.z
        ));
    }
    ok_json(format!(
        "\"object_count\":{},\"scene_bounds\":{{\"min\":[{:.4},{:.4},{:.4}],\"max\":[{:.4},{:.4},{:.4}],\"center\":[{:.4},{:.4},{:.4}],\"size\":[{:.4},{:.4},{:.4}]}},\"objects\":[{}]",
        items.len(),
        smn.x, smn.y, smn.z, smx.x, smx.y, smx.z,
        scenter.x, scenter.y, scenter.z, ssize.x, ssize.y, ssize.z,
        items.join(",")
    ))
}

fn cmd_frame_scene(st: &mut AppState, req: &JsonVal) -> String {
    st.finish_all_tweens();
    let bounds = if let Some(id) = req.get_u64("id").filter(|&v| v > 0) {
        match st.scene.objects.iter().find(|o| o.id == id) {
            Some(o) => st.scene.object_world_bounds(o, None),
            None => return err_json("Object not found"),
        }
    } else {
        st.scene.scene_world_bounds(None)
    };
    let (mn, mx) = match bounds {
        Some(b) => b,
        None => (Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)),
    };
    let center = (mn + mx) * 0.5;
    let size = mx - mn;
    let radius = (size.length() * 0.5).max(0.25);
    let padding = req.get_f32("padding").unwrap_or(1.25).clamp(0.7, 3.5);
    let half_fov = (st.camera.fov_deg.clamp(20.0, 90.0) * 0.5).to_radians();
    let dist = (radius / half_fov.sin().max(0.15) * padding).clamp(0.8, 60.0);

    st.camera.target = center;
    st.camera.distance = dist;
    if let Some(y) = req.get_f32("yaw_deg") {
        st.camera.yaw_deg = y;
    }
    if let Some(p) = req.get_f32("pitch_deg") {
        st.camera.pitch_deg = p.clamp(-88.0, 88.0);
    }

    ok_json(format!(
        "\"yaw_deg\":{:.2},\"pitch_deg\":{:.2},\"distance\":{:.3},\"target\":[{:.4},{:.4},{:.4}],\"bounds_min\":[{:.4},{:.4},{:.4}],\"bounds_max\":[{:.4},{:.4},{:.4}],\"bounds_size\":[{:.4},{:.4},{:.4}]",
        st.camera.yaw_deg, st.camera.pitch_deg, st.camera.distance,
        center.x, center.y, center.z,
        mn.x, mn.y, mn.z, mx.x, mx.y, mx.z,
        size.x, size.y, size.z
    ))
}

fn cmd_create_group(st: &mut AppState, req: &JsonVal) -> String {
    let base = req.get_str("name").unwrap_or("Group").trim();
    let base = if base.is_empty() { "Group" } else { base };
    let existing = st.scene.objects.iter().filter(|o| o.kind == forgemesh_core::scene::ObjectKind::Group).count();
    let name = if existing == 0 && base == "Group" { "Group".to_string() } else if base == "Group" { format!("Group_{}", existing + 1) } else { base.to_string() };
    st.scene.push_undo("Create Group");
    let id = st.scene.add_group(name.clone());
    st.rebuild_buffers();
    ok_json(format!(r#""id":{},"name":"{}","kind":"group""#, id, escape_json(&name)))
}

fn cmd_group_selected(st: &mut AppState, req: &JsonVal) -> String {
    let base = req.get_str("name").unwrap_or("Group").trim();
    let base = if base.is_empty() { "Group" } else { base };
    let existing = st.scene.objects.iter().filter(|o| o.kind == forgemesh_core::scene::ObjectKind::Group).count();
    let name = if existing == 0 && base == "Group" { "Group".to_string() } else if base == "Group" { format!("Group_{}", existing + 1) } else { base.to_string() };
    st.scene.push_undo("Group Selected");
    let id = st.scene.group_selected(name.clone());
    st.rebuild_buffers();
    ok_json(format!(r#""id":{},"name":"{}","kind":"group""#, id, escape_json(&name)))
}

fn cmd_ungroup(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No group or parent object selected"),
    };
    st.scene.push_undo("Ungroup");
    match st.scene.ungroup(id) {
        Ok(cnt) => {
            st.rebuild_buffers();
            ok_json(format!(r#""id":{},"ungrouped_children":{}"#, id, cnt))
        }
        Err(e) => err_json(&e),
    }
}

fn cmd_set_parent(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return err_json("No target object selected"),
    };
    let parent_id = req.get_u64("parent_id").filter(|&v| v > 0);
    st.scene.push_undo("Set Parent");
    if let Err(e) = st.scene.set_parent(id, parent_id) {
        return err_json(&e);
    }
    let children: Vec<String> = st.scene.children_of(id).into_iter().map(|c| c.to_string()).collect();
    let pid_json = parent_id.map(|p| p.to_string()).unwrap_or_else(|| "null".into());
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"parent_id\":{},\"children_ids\":[{}]",
        id, pid_json, children.join(",")
    ))
}

fn cmd_add_camera(st: &mut AppState, req: &JsonVal) -> String {
    let name = req.get_str("name").unwrap_or("Camera");
    let pos_v = req.get_vec3("position").unwrap_or([4.2, 2.8, 4.4]);
    let pos = Vec3::new(pos_v[0], pos_v[1], pos_v[2]);
    let look_at = req.get_vec3("look_at").map(|t| Vec3::new(t[0], t[1], t[2]));
    let fov_deg = req.get_f32("fov_deg").unwrap_or(45.0).clamp(15.0, 120.0);
    let set_active = req.get_bool("set_active").unwrap_or(true);

    st.scene.push_undo("Add Camera");
    let prev_active = st.scene.active_camera_id;
    let id = st.scene.add_camera(name, pos, look_at, fov_deg);
    if !set_active && prev_active.is_some() {
        st.scene.active_camera_id = prev_active;
    }
    if let Some(obj) = st.scene.objects.iter_mut().find(|o| o.id == id) {
        apply_common_props(obj, req);
    }
    if let Some(pid) = req.get_u64("parent_id") {
        if pid > 0 {
            let _ = st.scene.set_parent(id, Some(pid));
        }
    }
    let final_name = st.scene.objects.iter().find(|o| o.id == id).map(|o| o.name.clone()).unwrap_or_else(|| name.to_string());
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"name\":\"{}\",\"kind\":\"camera\",\"active\":{},\"fov_deg\":{:.1}",
        id, escape_json(&final_name), st.scene.active_camera_id == Some(id), fov_deg
    ))
}

fn cmd_add_light(st: &mut AppState, req: &JsonVal) -> String {
    let kind_str = req.get_str("kind").unwrap_or("point").to_ascii_lowercase();
    let kind = match kind_str.as_str() {
        "sun" | "directional" => LightKind::Sun,
        "spot" => LightKind::Spot,
        "area" => LightKind::Area,
        _ => LightKind::Point,
    };
    let default_name = match kind {
        LightKind::Sun => "Sun",
        LightKind::Point => "Point",
        LightKind::Spot => "Spot",
        LightKind::Area => "Area",
    };
    let name = req.get_str("name").unwrap_or(default_name);
    let pos_v = req.get_vec3("position").unwrap_or([2.5, 3.8, 2.5]);
    let pos = Vec3::new(pos_v[0], pos_v[1], pos_v[2]);
    let col_v = req.get_vec3("color").unwrap_or([1.0, 0.96, 0.90]);
    let color = Color::rgb(col_v[0].clamp(0.0, 1.0), col_v[1].clamp(0.0, 1.0), col_v[2].clamp(0.0, 1.0));
    let intensity = req.get_f32("intensity").unwrap_or(2.4).clamp(0.0, 20.0);

    st.scene.push_undo("Add Light");
    let id = st.scene.add_light_object(name, kind, pos, color, intensity);
    if let Some(obj) = st.scene.objects.iter_mut().find(|o| o.id == id) {
        apply_common_props(obj, req);
    }
    if let Some(pid) = req.get_u64("parent_id") {
        if pid > 0 {
            let _ = st.scene.set_parent(id, Some(pid));
        }
    }
    let final_name = st.scene.objects.iter().find(|o| o.id == id).map(|o| o.name.clone()).unwrap_or_else(|| name.to_string());
    st.scene.sync_lights_from_objects();
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"name\":\"{}\",\"kind\":\"{}\",\"intensity\":{:.2}",
        id, escape_json(&final_name), ObjectKind::Light(kind).as_str(), intensity
    ))
}

fn cmd_set_camera_pov(st: &mut AppState, req: &JsonVal) -> String {
    if let Some(cid) = req.get_u64("camera_id").filter(|&v| v > 0) {
        if let Err(e) = st.scene.set_active_camera(cid) {
            return err_json(&e);
        }
    }
    if req.get_bool("align_to_view").unwrap_or(false) {
        let eye = st.camera.eye();
        let target = st.camera.target;
        let fov = st.camera.fov_deg;
        let cid = match st.scene.active_camera_object() {
            Some(c) => c.id,
            None => st.scene.add_camera("Camera", eye, Some(target), fov),
        };
        if let Some(cam) = st.scene.objects.iter_mut().find(|o| o.id == cid) {
            cam.transform.position = eye;
            cam.transform.rotation_deg = look_at_euler_deg(eye, target);
            cam.camera_fov_deg = fov;
        }
    }
    if let Some(en) = req.get_bool("enabled") {
        if en && st.scene.active_camera_object().is_none() {
            let eye = st.camera.eye();
            let target = st.camera.target;
            let fov = st.camera.fov_deg;
            st.scene.add_camera("Camera", eye, Some(target), fov);
        }
        st.camera_pov_mode = en;
    }
    st.rebuild_buffers();
    let active_id = st.scene.active_camera_object().map(|c| c.id.to_string()).unwrap_or_else(|| "null".into());
    ok_json(format!(
        "\"camera_pov\":{},\"active_camera_id\":{}",
        st.camera_pov_mode, active_id
    ))
}

fn cmd_set_ai_watch(st: &mut AppState, req: &JsonVal) -> String {
    let enabled = req.get_bool("enabled").unwrap_or(true);
    st.ai_live_watch = enabled;
    if !enabled {
        st.finish_all_tweens();
    }
    ok_json(format!("\"ai_live_watch\":{}", enabled))
}

fn cmd_flush_tweens(st: &mut AppState) -> String {
    st.finish_all_tweens();
    ok_json("\"flushed\":true".to_string())
}

fn cmd_ai_focus(st: &mut AppState, req: &JsonVal) -> String {
    let id = match find_target_id(st, req, "id") {
        Some(v) => v,
        None => return ok_json("\"focused\":false".to_string()),
    };
    st.scene.select_single(id);
    if let Some(tool) = req.get_str("tool") {
        if matches!(tool, "move" | "rotate" | "scale" | "select") {
            st.set_active_tool(tool);
        }
    }
    let dur = req.get_f32("duration").unwrap_or(0.18).clamp(0.05, 0.8);
    if req.get_bool("pop_in").unwrap_or(false) {
        st.start_spawn_pop_tween(id, dur);
    } else if let Some(obj) = st.scene.objects.iter().find(|o| o.id == id) {
        let to_pos = obj.transform.position;
        let to_rot = obj.transform.rotation_deg;
        let to_scale = obj.transform.scale;
        let from_pos = req.get("from_pos").and_then(|v| {
            let a = parse_f32_vec(v);
            if a.len() >= 3 { Some(Vec3::new(a[0], a[1], a[2])) } else { None }
        }).unwrap_or(to_pos);
        let from_rot = req.get("from_rot").and_then(|v| {
            let a = parse_f32_vec(v);
            if a.len() >= 3 { Some(Vec3::new(a[0], a[1], a[2])) } else { None }
        }).unwrap_or(to_rot);
        let from_scale = req.get("from_scale").and_then(|v| {
            let a = parse_f32_vec(v);
            if a.len() >= 3 { Some(Vec3::new(a[0], a[1], a[2])) } else { None }
        }).unwrap_or(to_scale);
        st.start_transform_tween(id, from_pos, from_rot, from_scale, to_pos, to_rot, to_scale, dur);
    }
    st.rebuild_buffers();
    ok_json(format!("\"focused\":true,\"id\":{}", id))
}

fn cmd_set_keyframe_curve(st: &mut crate::AppState, req: &JsonVal) -> String {
    let easing = req
        .get_str("easing")
        .map(forgemesh_core::anim::Easing::from_str_loose)
        .unwrap_or(forgemesh_core::anim::Easing::Bezier);
    let curve_vals = req.get("curve").map(parse_f32_vec).unwrap_or_default();
    let curve = if curve_vals.len() >= 4 {
        [
            curve_vals[0].clamp(0.0, 1.0),
            curve_vals[1].clamp(-0.8, 1.8),
            curve_vals[2].clamp(0.0, 1.0),
            curve_vals[3].clamp(-0.8, 1.8),
        ]
    } else {
        forgemesh_core::anim::DEFAULT_BEZIER_CURVE
    };
    let apply_all = req.get_bool("all").unwrap_or(false);
    let req_frame = req.get_f32("frame").map(|f| f.round() as i32);
    let cur_frame = st.scene.timeline.current_frame;
    let mut updated = 0usize;

    if let Some(obj) = st.scene.selected_mut() {
        if apply_all {
            let frames: Vec<i32> = obj.anim_track.keyframes.iter().map(|k| k.frame).collect();
            for f in frames {
                if obj.anim_track.set_keyframe_curve(f, easing, curve) {
                    updated += 1;
                }
            }
        } else {
            let target_frame = req_frame.or_else(|| {
                obj.anim_track
                    .keyframes
                    .iter()
                    .rev()
                    .find(|k| (k.frame as f32) <= cur_frame)
                    .or_else(|| obj.anim_track.keyframes.first())
                    .map(|k| k.frame)
            });
            if let Some(tf) = target_frame {
                if obj.anim_track.set_keyframe_curve(tf, easing, curve) {
                    updated += 1;
                }
            }
        }
    }
    st.scene.timeline.default_easing = easing;
    st.evaluate_timeline_frame(cur_frame);
    st.rebuild_buffers();
    ok_json(format!(
        "\"updated\":{},\"easing\":\"{}\",\"curve\":[{:.3},{:.3},{:.3},{:.3}]",
        updated,
        easing.as_str(),
        curve[0], curve[1], curve[2], curve[3]
    ))
}

fn cmd_set_keyframe_value(st: &mut crate::AppState, req: &JsonVal) -> String {
    let frame = match req.get_f32("frame") {
        Some(f) => f.round() as i32,
        None => return err_json("Missing 'frame'"),
    };
    let channel = req.get_str("channel").unwrap_or("pos");
    let axis = req.get_f32("axis").unwrap_or(0.0).round() as usize;
    let value = match req.get_f32("value") {
        Some(v) => v,
        None => return err_json("Missing 'value'"),
    };
    let cur_frame = st.scene.timeline.current_frame;
    let ok = st
        .scene
        .selected_mut()
        .map(|o| o.anim_track.set_keyframe_value(frame, channel, axis, value))
        .unwrap_or(false);
    st.evaluate_timeline_frame(cur_frame);
    st.rebuild_buffers();
    ok_json(format!("\"updated\":{}", ok))
}

fn cmd_set_physics(st: &mut crate::AppState, req: &JsonVal) -> String {
    if let Some(gy) = req.get_f32("gravity") {
        st.scene.physics.gravity.y = gy.clamp(-40.0, 40.0);
    }
    if let Some(fl) = req.get_bool("floor_enabled") {
        st.scene.physics.floor_enabled = fl;
    }
    let target_name = req.get_str("object").map(|s| s.to_string());
    let obj_opt = if let Some(ref name) = target_name {
        st.scene.objects.iter_mut().find(|o| o.name.eq_ignore_ascii_case(name))
    } else {
        st.scene.selected_mut()
    };
    if let Some(obj) = obj_opt {
        if let Some(bt) = req.get_str("body_type") {
            obj.physics.body_type = forgemesh_core::physics::RigidBodyType::from_str_loose(bt);
        }
        if let Some(sh) = req.get_str("shape") {
            obj.physics.shape = forgemesh_core::physics::ColliderShape::from_str_loose(sh);
        }
        if let Some(m) = req.get_f32("mass") {
            obj.physics.mass = m.clamp(0.05, 1000.0);
        }
        if let Some(b) = req.get_f32("bounciness") {
            obj.physics.bounciness = b.clamp(0.0, 1.0);
        }
        if let Some(f) = req.get_f32("friction") {
            obj.physics.friction = f.clamp(0.0, 1.0);
        }
        if let Some(v) = req.get("velocity") {
            let a = parse_f32_vec(v);
            if a.len() >= 3 {
                obj.physics.initial_velocity = Vec3::new(a[0], a[1], a[2]);
                obj.physics.velocity = obj.physics.initial_velocity;
            }
        }
    }
    st.rebuild_buffers();
    ok_json(format!(
        "\"physics_live\":{},\"gravity\":{:.2},\"floor\":{}",
        st.physics_live, st.scene.physics.gravity.y, st.scene.physics.floor_enabled
    ))
}

fn cmd_physics_control(st: &mut crate::AppState, req: &JsonVal) -> String {
    let action = req.get_str("action").unwrap_or("toggle").to_ascii_lowercase();
    match action.as_str() {
        "play" => {
            if forgemesh_core::physics::active_body_count(&st.scene) == 0 {
                return err_json("Set at least one object to Active rigid body first");
            }
            if !st.scene.physics.sim_running {
                forgemesh_core::physics::snapshot_initial_poses(&mut st.scene);
            }
            st.physics_live = true;
            ok_json("\"physics_live\":true,\"msg\":\"Physics Sim Playing\"".into())
        }
        "pause" => {
            st.physics_live = false;
            ok_json("\"physics_live\":false,\"msg\":\"Physics Sim Paused\"".into())
        }
        "toggle" => {
            if st.physics_live {
                st.physics_live = false;
                ok_json("\"physics_live\":false,\"msg\":\"Physics Sim Paused\"".into())
            } else {
                if forgemesh_core::physics::active_body_count(&st.scene) == 0 {
                    return err_json("Set an object to Active first (or tap +Tower Demo)");
                }
                if !st.scene.physics.sim_running {
                    forgemesh_core::physics::snapshot_initial_poses(&mut st.scene);
                }
                st.physics_live = true;
                ok_json("\"physics_live\":true,\"msg\":\"Physics Sim Playing\"".into())
            }
        }
        "step" => {
            st.physics_live = false;
            let stepped = forgemesh_core::physics::step_scene_physics(&mut st.scene, 1.0 / 30.0);
            st.rebuild_buffers();
            ok_json(format!("\"stepped\":{},\"msg\":\"Stepped Physics\"", stepped))
        }
        "reset" => {
            st.physics_live = false;
            forgemesh_core::physics::reset_physics(&mut st.scene);
            st.rebuild_buffers();
            ok_json("\"physics_live\":false,\"msg\":\"Physics Reset to Start Pose\"".into())
        }
        "bake" => {
            st.physics_live = false;
            let s_f = st.scene.timeline.start_frame;
            let e_f = st.scene.timeline.end_frame;
            let keys = forgemesh_core::physics::bake_physics_to_keyframes(&mut st.scene, s_f, e_f);
            st.rebuild_buffers();
            ok_json(format!(
                "\"baked_keys\":{},\"msg\":\"Baked {} physics keyframes (F{}-F{})\"",
                keys, keys, s_f, e_f
            ))
        }
        "demo_tower" => {
            st.physics_live = false;
            forgemesh_core::physics::spawn_tower_demo(&mut st.scene);
            st.camera.yaw_deg = 32.0;
            st.camera.pitch_deg = 22.0;
            st.camera.distance = 12.0;
            st.camera.target = Vec3::new(0.0, 1.4, 0.5);
            st.physics_live = true;
            st.rebuild_buffers();
            ok_json("\"physics_live\":true,\"msg\":\"Tower Smash Demo Running!\"".into())
        }
        "demo_bounce" => {
            st.physics_live = false;
            forgemesh_core::physics::spawn_bounce_demo(&mut st.scene);
            st.camera.yaw_deg = 12.0;
            st.camera.pitch_deg = 16.0;
            st.camera.distance = 10.5;
            st.camera.target = Vec3::new(0.0, 2.0, 0.0);
            st.physics_live = true;
            st.rebuild_buffers();
            ok_json("\"physics_live\":true,\"msg\":\"Bounce Demo Running!\"".into())
        }
        other => err_json(&format!("Unknown physics_control action '{}'", other)),
    }
}


fn cmd_vfx_set_texture(st: &mut crate::AppState, req: &JsonVal) -> String {
    use forgemesh_core::vfx::{FlipbookLayout, VfxTexture};
    let clear = req.get_bool("clear").unwrap_or(false);
    let em = match st.scene.vfx.selected_mut() {
        Some(e) => e,
        None => return err_json("No ParticleEmitter selected"),
    };
    if clear {
        em.custom_texture = None;
        em.texture_name = em.flipbook.style.as_str().to_string();
        st.rebuild_buffers();
        return ok_json(format!(r#""vfx":{}"#, st.scene.vfx.to_json()));
    }
    let w = req.get_usize("width").unwrap_or(0);
    let h = req.get_usize("height").unwrap_or(0);
    let b64 = match req.get_str("rgba_b64") {
        Some(s) if !s.is_empty() => s,
        _ => return err_json("Missing 'rgba_b64' field"),
    };
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return err_json("VFX texture width/height must be between 1 and 512");
    }
    let bytes = forgemesh_core::io_import::decode_base64(b64);
    if bytes.len() < w * h * 4 {
        return err_json("Decoded RGBA byte length does not match width * height * 4");
    }
    let name = req.get_str("name").unwrap_or("CustomTexture").trim();
    em.custom_texture = Some(VfxTexture {
        width: w as u32,
        height: h as u32,
        rgba: bytes[..(w * h * 4)].to_vec(),
    });
    em.texture_name = if name.is_empty() { "CustomTexture".to_string() } else { name.to_string() };
    if req.get_bool("auto_flipbook").unwrap_or(false) && em.flipbook.layout == FlipbookLayout::None {
        em.flipbook.set_layout(FlipbookLayout::Grid4x4);
    }
    st.rebuild_buffers();
    ok_json(format!(r#""vfx":{}"#, st.scene.vfx.to_json()))
}

fn cmd_vfx_get_state(st: &mut crate::AppState) -> String {
    ok_json(format!("\"vfx\":{}", st.scene.vfx.to_json()))
}

fn cmd_vfx_update(st: &mut crate::AppState, req: &JsonVal) -> String {
    use forgemesh_core::vfx::{ColorStop, EmissionDirection, EmitterShape, FlipbookLayout, FlipbookMode, FlipbookStyle, NumberKey, NumberSequence, ColorSequence, ParticleOrientation, ShapeStyle};
    let act_s = req.get_str("action").unwrap_or("");
    if !matches!(act_s, "delete_emitter" | "add_emitter" | "toggle_emitter" | "select_emitter") {
        if st.scene.vfx.emitters.is_empty() && req.get("compositor").is_none() {
            st.scene.vfx.ensure_default_emitter();
        }
    }

    if let Some(act) = req.get_str("action") {
        match act.to_ascii_lowercase().as_str() {
            "play" => { st.scene.vfx.playing = true; }
            "pause" => { st.scene.vfx.playing = false; }
            "toggle" => { st.scene.vfx.playing = !st.scene.vfx.playing; }
            "burst" => {
                let cnt = req.get_f32("count").unwrap_or(32.0).round() as u32;
                st.scene.vfx.burst(cnt);
            }
            "reset" => { st.scene.vfx.reset(); }
            "add_emitter" => {
                let preset = req.get_str("preset").unwrap_or("default");
                st.scene.vfx.add_emitter(preset);
            }
            "delete_emitter" => {
                if !st.scene.vfx.emitters.is_empty() {
                    let idx = req.get_f32("idx").map(|v| v.round() as usize).unwrap_or(st.scene.vfx.selected_emitter);
                    let idx = idx.min(st.scene.vfx.emitters.len() - 1);
                    st.scene.vfx.emitters.remove(idx);
                    if st.scene.vfx.emitters.is_empty() {
                        st.scene.vfx.selected_emitter = 0;
                        st.scene.vfx.playing = false;
                    } else {
                        st.scene.vfx.selected_emitter = idx.min(st.scene.vfx.emitters.len() - 1);
                    }
                }
            }
            "toggle_emitter" => {
                if !st.scene.vfx.emitters.is_empty() {
                    let idx = req.get_f32("idx").map(|v| v.round() as usize).unwrap_or(st.scene.vfx.selected_emitter);
                    let idx = idx.min(st.scene.vfx.emitters.len() - 1);
                    st.scene.vfx.emitters[idx].enabled = !st.scene.vfx.emitters[idx].enabled;
                }
            }
            "rename_emitter" => {
                if let Some(nm) = req.get_str("name") {
                    let clean = nm.trim();
                    if !clean.is_empty() {
                        if let Some(em) = st.scene.vfx.selected_mut() {
                            em.name = clean.to_string();
                        }
                    }
                }
            }
            "select_emitter" => {
                if let Some(i) = req.get_f32("idx") {
                    let idx = (i.round() as usize).min(st.scene.vfx.emitters.len().saturating_sub(1));
                    st.scene.vfx.selected_emitter = idx;
                }
            }
            "preset" => {
                let p_name = req.get_str("preset").unwrap_or("fire");
                if let Some(em) = st.scene.vfx.selected_mut() {
                    em.apply_preset(p_name);
                }
                st.scene.vfx.playing = true;
            }
            "comp_preset" => {
                let p_name = req.get_str("preset").unwrap_or("neutral");
                st.scene.vfx.compositor.apply_preset(p_name);
            }
            "toggle_node" => {
                if let Some(nid) = req.get_f32("node_id") {
                    let id = nid.round() as u32;
                    if let Some(n) = st.scene.vfx.nodes.iter_mut().find(|n| n.id == id) {
                        n.enabled = !n.enabled;
                    }
                }
            }
            "move_node" => {
                if let Some(nid) = req.get_f32("node_id") {
                    let id = nid.round() as u32;
                    let nx = req.get_f32("x").unwrap_or(40.0);
                    let ny = req.get_f32("y").unwrap_or(40.0);
                    if let Some(n) = st.scene.vfx.nodes.iter_mut().find(|n| n.id == id) {
                        n.x = nx;
                        n.y = ny;
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(em) = st.scene.vfx.selected_mut() {
        if let Some(pv) = req.get("pos") {
            let a = parse_f32_vec(pv);
            if a.len() >= 3 {
                let new_pos = Vec3::new(a[0], a[1], a[2]);
                let delta = new_pos - em.position;
                em.position = new_pos;
                if em.locked_to_part {
                    for p in &mut em.particles {
                        p.pos += delta;
                    }
                }
            }
        }
        if let Some(pid_v) = req.get("parent_id") {
            let pid = pid_v.as_f64().map(|v| v.round() as u64).unwrap_or(0);
            em.parent_id = if pid > 0 { Some(pid) } else { None };
        }
        if let Some(sh) = req.get_str("shape") { em.shape = EmitterShape::from_str_loose(sh); }
        if let Some(ss) = req.get_str("shape_style") { em.shape_style = ShapeStyle::from_str_loose(ss); }
        if let Some(ed) = req.get_str("emission_dir") { em.emission_dir = EmissionDirection::from_str_loose(ed); }
        if let Some(or) = req.get_str("orientation") { em.orientation = ParticleOrientation::from_str_loose(or); }
        if let Some(v) = req.get_f32("radius") { em.shape_radius = v.clamp(0.05, 10.0); }
        if let Some(v) = req.get_f32("rate") { em.rate = v.clamp(0.0, 200.0); }
        if let Some(v) = req.get_f32("lifetime") { em.lifetime = v.clamp(0.15, 10.0); }
        if let Some(v) = req.get_f32("speed") { em.speed = v.clamp(0.0, 20.0); }
        if let Some(v) = req.get_f32("spread") { em.spread_deg = v.clamp(0.0, 180.0); }
        if let Some(v) = req.get_f32("size") { em.base_size = v.clamp(0.05, 5.0); }
        if let Some(v) = req.get_f32("glow") { em.glow = v.clamp(0.2, 6.0); }
        if let Some(v) = req.get_f32("light_emission") { em.light_emission = v.clamp(0.0, 1.0); }
        if let Some(v) = req.get_f32("squash") { em.squash = v.clamp(-2.0, 2.0); }
        if let Some(v) = req.get_f32("rot_speed") { em.rot_speed = v.clamp(-360.0, 360.0); }
        if let Some(v) = req.get_f32("time_scale") { em.time_scale = v.clamp(0.0, 3.0); }
        if let Some(b) = req.get_bool("locked_to_part") { em.locked_to_part = b; }
        if let Some(tn) = req.get_str("texture_style") {
            em.flipbook.style = FlipbookStyle::from_str_loose(tn);
            em.custom_texture = None;
            em.texture_name = em.flipbook.style.as_str().to_string();
        }
        if let Some(cv) = req.get("curve") {
            let a = parse_f32_vec(cv);
            if a.len() >= 4 {
                em.curve = [a[0].clamp(0.0, 1.0), a[1].clamp(-0.8, 1.8), a[2].clamp(0.0, 1.0), a[3].clamp(-0.8, 1.8)];
            }
        }
        for (field, target) in [("size_seq", 0u8), ("speed_seq", 1u8), ("opacity_seq", 2u8)] {
            if let Some(arr) = req.get(field).and_then(|v| v.as_arr()) {
                let mut keys = Vec::new();
                for item in arr {
                    let t = item.get_f32("t").unwrap_or(0.0).clamp(0.0, 1.0);
                    let v = item.get_f32("v").unwrap_or(1.0).clamp(0.0, 3.0);
                    keys.push(NumberKey { time: t, value: v });
                }
                if !keys.is_empty() {
                    let seq = NumberSequence::new(keys);
                    match target {
                        0 => em.size_seq = seq,
                        1 => em.speed_seq = seq,
                        _ => em.opacity_seq = seq,
                    }
                }
            }
        }
        if let Some(arr) = req.get("color_seq").and_then(|v| v.as_arr()) {
            let mut stops = Vec::new();
            for item in arr {
                let t = item.get_f32("t").unwrap_or(0.0).clamp(0.0, 1.0);
                let c = item.get("c").map(parse_f32_vec).unwrap_or_else(|| vec![1.0, 1.0, 1.0]);
                if c.len() >= 3 {
                    stops.push(ColorStop { time: t, color: Color::rgb(c[0], c[1], c[2]) });
                }
            }
            if !stops.is_empty() {
                em.color_seq = ColorSequence::new(stops);
            }
        }
        if let Some(fb) = req.get("flipbook") {
            if let Some(st_s) = fb.get_str("style") {
                em.flipbook.style = FlipbookStyle::from_str_loose(st_s);
                if em.custom_texture.is_none() {
                    em.texture_name = em.flipbook.style.as_str().to_string();
                }
            }
            if let Some(ly) = fb.get_str("layout") {
                em.flipbook.set_layout(FlipbookLayout::from_str_loose(ly));
            }
            if let Some(md) = fb.get_str("mode") {
                em.flipbook.mode = FlipbookMode::from_str_loose(md);
                em.flipbook.play_over_life = em.flipbook.mode == FlipbookMode::OneShot;
            }
            if let Some(r) = fb.get_f32("rows") {
                em.flipbook.rows = (r.round() as u32).clamp(1, 8);
                em.flipbook.sync_layout_from_dims();
            }
            if let Some(c) = fb.get_f32("cols") {
                em.flipbook.cols = (c.round() as u32).clamp(1, 8);
                em.flipbook.sync_layout_from_dims();
            }
            if let Some(fps) = fb.get_f32("fps") { em.flipbook.fps = fps.clamp(1.0, 60.0); }
            if let Some(ol) = fb.get_bool("over_life") {
                em.flipbook.play_over_life = ol;
                em.flipbook.mode = if ol { FlipbookMode::OneShot } else { FlipbookMode::Loop };
            }
            if let Some(sr) = fb.get_bool("start_random") { em.flipbook.start_random = sr; }
        }
        if let Some(ff) = req.get("forces") {
            if let Some(gy) = ff.get_f32("grav_y") { em.forces.gravity.y = gy.clamp(-25.0, 25.0); }
            if let Some(wx) = ff.get_f32("wind_x") { em.forces.wind.x = wx.clamp(-15.0, 15.0); }
            if let Some(wz) = ff.get_f32("wind_z") { em.forces.wind.z = wz.clamp(-15.0, 15.0); }
            if let Some(vx) = ff.get_f32("vortex") { em.forces.vortex_strength = vx.clamp(-15.0, 15.0); }
            if let Some(tb) = ff.get_f32("turb") { em.forces.turbulence = tb.clamp(0.0, 6.0); }
            if let Some(dg) = ff.get_f32("drag") { em.forces.drag = dg.clamp(0.0, 4.0); }
            if let Some(at) = ff.get_f32("attract") { em.forces.attractor_strength = at.clamp(-15.0, 15.0); }
            if let Some(fb) = ff.get_bool("floor_bounce") { em.forces.floor_bounce = fb; }
        }
    }

    if let Some(cp) = req.get("compositor") {
        let c = &mut st.scene.vfx.compositor;
        if let Some(en) = cp.get_bool("enabled") { c.enabled = en; }
        if let Some(ex) = cp.get_f32("exposure") { c.exposure = ex.clamp(0.3, 3.0); c.enabled = true; }
        if let Some(ct) = cp.get_f32("contrast") { c.contrast = ct.clamp(0.4, 2.2); c.enabled = true; }
        if let Some(sa) = cp.get_f32("saturation") { c.saturation = sa.clamp(0.0, 2.5); c.enabled = true; }
        if let Some(bl) = cp.get_f32("bloom") { c.bloom = bl.clamp(0.0, 2.5); c.enabled = true; }
        if let Some(vg) = cp.get_f32("vignette") { c.vignette = vg.clamp(0.0, 1.0); c.enabled = true; }
        if let Some(ti) = cp.get("tint") {
            let a = parse_f32_vec(ti);
            if a.len() >= 3 { c.tint = [a[0].clamp(0.2, 1.8), a[1].clamp(0.2, 1.8), a[2].clamp(0.2, 1.8)]; c.enabled = true; }
        }
    }

    st.rebuild_buffers();
    ok_json(format!("\"vfx\":{}", st.scene.vfx.to_json()))
}

// ============================================================================
// PURE-RUST EDIT-MODE / 3D FACE PAINTING MCP COMMAND (v6.1.0)
// ============================================================================

fn cmd_paint_faces(st: &mut AppState, req: &JsonVal) -> String {
    let tid = match find_target_id(st, req, "id") {
        Some(i) => i,
        None => return err_json("No target object selected or specified"),
    };
    let op = req
        .get_str("operation")
        .or_else(|| req.get_str("op"))
        .unwrap_or("fill_faces")
        .trim()
        .to_ascii_lowercase();
    let col = req
        .get_vec3("color")
        .map(|c| Color::rgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)))
        .unwrap_or(st.paint_color);
    let col_b = req
        .get_vec3("color_b")
        .map(|c| Color::rgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)))
        .unwrap_or(Color::rgb(col.r * 0.25, col.g * 0.25, col.b * 0.30));
    let opacity = req.get_f32("opacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let strength = req.get_f32("strength").unwrap_or(0.75).clamp(0.05, 1.0);
    let radius = req.get_f32("radius").unwrap_or(st.brush_radius).clamp(0.02, 20.0);
    let sharp = req.get_bool("sharp_edges").unwrap_or(true);
    let angle_deg = req.get_f32("angle_deg").unwrap_or(45.0);
    let color_tol = req.get_f32("color_tol").unwrap_or(0.18);

    let mut faces: Vec<usize> = req
        .get("faces")
        .and_then(|v| v.as_arr())
        .map(|arr| arr.iter().filter_map(|x| x.as_usize()).collect())
        .unwrap_or_default();
    if faces.is_empty() && st.scene.selected_id == Some(tid) && !st.selected_faces.is_empty() {
        faces = st.selected_faces.iter().copied().collect();
    }

    if op == "eyedropper" || op == "sample" {
        let fi = req.get_u64("seed_face").map(|x| x as usize).or_else(|| faces.first().copied()).unwrap_or(0);
        let obj = match st.scene.objects.iter().find(|o| o.id == tid) {
            Some(o) => o,
            None => return err_json("Target object not found"),
        };
        let c = forgemesh_core::material::sample_face_color(&obj.mesh, fi).unwrap_or(Color::WHITE);
        st.paint_color = c;
        return ok_json(format!(
            "\"id\":{},\"operation\":\"eyedropper\",\"face\":{},\"color\":[{:.4},{:.4},{:.4}]",
            tid, fi, c.r, c.g, c.b
        ));
    }

    st.scene.push_undo(&format!("Paint {}", op));
    let affected = {
        let obj = match st.scene.objects.iter_mut().find(|o| o.id == tid) {
            Some(o) => o,
            None => return err_json("Target object not found"),
        };
        match op.as_str() {
            "bucket_flood" | "bucket" | "flood" => {
                let seed = req
                    .get_u64("seed_face")
                    .map(|x| x as usize)
                    .or_else(|| faces.first().copied())
                    .unwrap_or(0);
                forgemesh_core::material::paint_bucket_flood(
                    &mut obj.mesh,
                    seed,
                    col,
                    opacity,
                    angle_deg,
                    color_tol,
                )
            }
            "fill_faces" | "faces" => {
                if faces.is_empty() {
                    faces = (0..obj.mesh.faces.len()).collect();
                }
                forgemesh_core::material::paint_faces(&mut obj.mesh, &faces, col, opacity, sharp)
            }
            "brush" | "dab" => {
                let world_pt = req
                    .get_vec3("center")
                    .map(|p| Vec3::new(p[0], p[1], p[2]))
                    .unwrap_or(obj.transform.position);
                let local_pt = world_pt - obj.transform.position;
                forgemesh_core::material::paint_vertices(&mut obj.mesh, local_pt, radius, col, strength)
            }
            "smudge" | "blur" => {
                let world_pt = req
                    .get_vec3("center")
                    .map(|p| Vec3::new(p[0], p[1], p[2]))
                    .unwrap_or(obj.transform.position);
                let local_pt = world_pt - obj.transform.position;
                forgemesh_core::material::paint_smudge_vertices(&mut obj.mesh, local_pt, radius, strength)
            }
            "erase" | "clear" => {
                if let Some(p) = req.get_vec3("center") {
                    let world_pt = Vec3::new(p[0], p[1], p[2]);
                    let local_pt = world_pt - obj.transform.position;
                    forgemesh_core::material::paint_erase_vertices(&mut obj.mesh, local_pt, radius, strength)
                } else {
                    if faces.is_empty() {
                        faces = (0..obj.mesh.faces.len()).collect();
                    }
                    forgemesh_core::material::paint_erase_faces(&mut obj.mesh, &faces)
                }
            }
            "gradient" => {
                let axis = req.get("axis").map(parse_axis).unwrap_or(1);
                let f_opt = if faces.is_empty() { None } else { Some(faces.as_slice()) };
                forgemesh_core::material::paint_gradient_mesh(&mut obj.mesh, col_b, col, axis, f_opt)
            }
            other => return err_json(&format!("Unknown paint_faces operation '{}'", other)),
        }
    };
    st.paint_color = col;
    st.rebuild_buffers();
    ok_json(format!(
        "\"id\":{},\"operation\":\"{}\",\"affected\":{}",
        tid, escape_json(&op), affected
    ))
}

/// Returns all Rust-hosted MCP tool definitions so McpBridgeService.java stays thin and frozen.
fn cmd_mcp_extra_tools() -> String {
    const TOOLS_JSON: &str = r#"[
  {"name":"paint_faces","description":"Edit-Mode 3D painting: bucket flood-fill contiguous faces, crisp face fill, 3D brush, smudge/blur, erase, gradient, or eyedropper.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"},"operation":{"type":"string","description":"bucket_flood | fill_faces | brush | smudge | erase | gradient | eyedropper"},"faces":{"type":"array","description":"Optional list of face indices"},"seed_face":{"type":"integer","description":"Seed face index for bucket_flood or eyedropper"},"color":{"type":"array","description":"Primary RGB color [r,g,b] in 0..1"},"color_b":{"type":"array","description":"Secondary RGB color [r,g,b] for gradient"},"axis":{"type":"string","description":"Gradient axis: x, y, or z"},"center":{"type":"array","description":"World-space [x,y,z] center for brush, smudge, or erase"},"radius":{"type":"number","description":"Brush radius in world units"},"strength":{"type":"number","description":"Brush/smudge/erase strength 0.05..1.0"},"opacity":{"type":"number","description":"Paint opacity 0..1"},"angle_deg":{"type":"number","description":"Bucket flood dihedral angle threshold in degrees (default 45)"},"color_tol":{"type":"number","description":"Bucket flood color tolerance (default 0.18)"},"sharp_edges":{"type":"boolean","description":"Split boundary vertices for razor-sharp face edges (default true)"}}}},
  {"name":"texture_get_settings","description":"Inspect all 10 categories of Blender Texture Settings & active procedural node for an object.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"}}}},
  {"name":"texture_update","description":"Update Blender Texture Settings: mapping/tiling, coordinates, projection, interpolation, color space, filtering, transform, PBR channels, preview mode, and UV overlay.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"},"wrap":{"type":"string","description":"repeat | tile | stretch | clip | extend | mirror"},"seamless":{"type":"boolean","description":"Enable seamless tiling"},"coord":{"type":"string","description":"uv | generated | object | camera | window | normal | reflection | position | geometry"},"projection":{"type":"string","description":"flat | box | sphere | tube"},"interpolation":{"type":"string","description":"linear | closest | cubic"},"color_space":{"type":"string","description":"srgb | non_color | linear"},"mipmap":{"type":"boolean","description":"Enable mipmaps"},"anisotropy":{"type":"integer","description":"Anisotropic filtering 1..16"},"filter_size":{"type":"number","description":"Filter size 0.1..10.0"},"resolution":{"type":"integer","description":"Texture resolution 64..2048"},"bit_depth":{"type":"integer","description":"8, 16, or 32"},"alpha_mode":{"type":"string","description":"straight | premultiplied | channel_packed | none"},"compression":{"type":"string","description":"none | fast | high"},"filtering":{"type":"string","description":"bilinear | trilinear | nearest | anisotropic"},"location":{"type":"array","description":"Texture transform location [x,y,z]"},"rotation_deg":{"type":"array","description":"Texture transform rotation [rx,ry,rz] in degrees"},"scale":{"type":"array","description":"Texture transform scale [sx,sy,sz]"},"offset":{"type":"array","description":"UV offset [u,v]"},"pivot":{"type":"array","description":"UV pivot [u,v]"},"mapping_type":{"type":"string","description":"point | texture | vector | normal"},"transform_orientation":{"type":"string","description":"uv | object | world | local"},"channel":{"type":"string","description":"base_color | roughness | metallic | normal | bump | displacement | alpha | emission | ao | height | specular"},"preview_mode":{"type":"string","description":"material | texture | rendered"},"uv_overlay":{"type":"boolean","description":"Show UV wireframe overlay"}}}},
  {"name":"texture_node","description":"Generate and bake any of the 11 Blender procedural Texture Nodes directly onto an object's texture.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"},"node":{"type":"string","description":"image | environment | noise | voronoi | musgrave | gradient | wave | checker | brick | white_noise | magic"},"scale":{"type":"number","description":"Pattern scale"},"detail":{"type":"number","description":"Octave detail 1..16"},"roughness":{"type":"number","description":"Fractal roughness 0..1"},"distortion":{"type":"number","description":"Domain warp distortion 0..10"},"color_a":{"type":"array","description":"Primary RGB color [r,g,b]"},"color_b":{"type":"array","description":"Secondary RGB color [r,g,b]"},"resolution":{"type":"integer","description":"Optional texture resolution 64..1024"}}}},
  {"name":"texture_image_op","description":"Run any of the 13 Blender Texture Image Operations on an object's texture.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"},"op":{"type":"string","description":"new | open | save | pack | unpack | reload | replace | generate | resize | flip_h | flip_v | rotate_90 | invert | convert"},"width":{"type":"integer","description":"Image width for new/generate/resize"},"height":{"type":"integer","description":"Image height for new/generate/resize"},"pattern":{"type":"string","description":"Pattern for generate: uv_grid | color_grid | blank | noise"},"color":{"type":"array","description":"Fill color [r,g,b] for new/blank"},"base64_data":{"type":"string","description":"Base64 PNG/JPEG/TGA/BMP/PPM bytes for open/replace"},"mode":{"type":"string","description":"Target mode for convert: grayscale | normal_map | bump | srgb | linear"}}}},
  {"name":"uv_edit_pro","description":"Run any of the 18 Blender UV Editing operations (unwrap, projections, pack/average/minimize stretch, pin/unpin, stitch, seams, reset, align, mirror).","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"},"op":{"type":"string","description":"unwrap | smart_uv_project | cube_projection | cylinder_projection | sphere_projection | project_from_view | pack_islands | average_islands_scale | minimize_stretch | pin | unpin | stitch | mark_seam | clear_seam | reset | align | mirror_u | mirror_v"},"verts":{"type":"array","description":"Optional vertex indices for pin/unpin/seams"},"axis":{"type":"string","description":"Alignment axis x or y for align"}}}},
  {"name":"create_group","description":"Create a new Explorer Group/Folder node in the scene hierarchy and optionally attach children.","inputSchema":{"type":"object","properties":{"name":{"type":"string","description":"Group name"},"parent_id":{"type":"integer","description":"Optional parent group/object ID"},"children_ids":{"type":"array","description":"Optional list of child object IDs to move into the group"}}}},
  {"name":"group_selected","description":"Group the currently selected objects (or specified IDs) into a new Explorer Group.","inputSchema":{"type":"object","properties":{"name":{"type":"string","description":"Group name"},"ids":{"type":"array","description":"Optional list of object IDs to group"}}}},
  {"name":"ungroup","description":"Dissolve an Explorer Group and reparent its children up one level.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Group ID to ungroup (defaults to selected)"}}}},
  {"name":"set_physics","description":"Configure rigid-body physics properties on an object.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"},"enabled":{"type":"boolean","description":"Enable physics on this object"},"body_type":{"type":"string","description":"dynamic | static | kinematic"},"mass":{"type":"number","description":"Rigid body mass > 0"},"restitution":{"type":"number","description":"Bounciness 0..1"},"friction":{"type":"number","description":"Surface friction 0..2"},"gravity_scale":{"type":"number","description":"Gravity multiplier"},"collider":{"type":"string","description":"box | sphere | capsule | mesh"}}}},
  {"name":"physics_control","description":"Control live rigid-body physics simulation (play, pause, step, reset).","inputSchema":{"type":"object","properties":{"operation":{"type":"string","description":"play | pause | step | reset"},"dt":{"type":"number","description":"Step delta time in seconds (default 0.0166)"},"steps":{"type":"integer","description":"Number of simulation steps for step (default 1)"}}}},
  {"name":"vfx_get_state","description":"Inspect the Roblox-style ParticleEmitter VFX system and post-processing compositor state.","inputSchema":{"type":"object","properties":{}}},
  {"name":"vfx_update","description":"Configure Roblox-style ParticleEmitter VFX presets, emission, forces, and post-processing compositor.","inputSchema":{"type":"object","properties":{"preset":{"type":"string","description":"fire | smoke | sparks | magic | snow | rain | plasma | explosion | dust | clear"},"enabled":{"type":"boolean","description":"Enable/disable VFX"},"rate":{"type":"number","description":"Particles per second"},"lifetime":{"type":"number","description":"Particle lifetime in seconds"},"speed":{"type":"number","description":"Initial speed"},"size":{"type":"number","description":"Particle size"},"color_start":{"type":"array","description":"Start RGB [r,g,b]"},"color_end":{"type":"array","description":"End RGB [r,g,b]"},"forces":{"type":"object","description":"Force fields: {gravity, wind, turbulence, drag, attract, floor_bounce}"},"compositor":{"type":"object","description":"Post-process: {enabled, exposure, contrast, saturation, bloom, vignette, tint}"}}}},
  {"name":"vfx_set_texture","description":"Upload a custom sprite/flipbook texture for the VFX particle emitter from base64 image bytes.","inputSchema":{"type":"object","properties":{"base64_data":{"type":"string","description":"Base64-encoded PNG/JPEG/TGA/BMP/PPM sprite image"},"emitter_index":{"type":"integer","description":"Emitter index (default 0)"}}}},
  {"name":"set_keyframe_curve","description":"Set animation keyframe interpolation and easing curve on an object's timeline track.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Target object ID (defaults to selected)"},"frame":{"type":"integer","description":"Keyframe frame number"},"interpolation":{"type":"string","description":"linear | bezier | constant | ease_in | ease_out | ease_in_out | bounce | elastic"}}}}
]"#;
    format!("{{\"ok\":true,\"tools\":{}}}", TOOLS_JSON)
}


fn cmd_get_paint_color(st: &AppState) -> String {
    let c = st.paint_color;
    ok_json(format!("\"color\":[{:.4},{:.4},{:.4}],\"hex\":\"#{:02X}{:02X}{:02X}\"", c.r, c.g, c.b, (c.r.clamp(0.0, 1.0) * 255.0).round() as u8, (c.g.clamp(0.0, 1.0) * 255.0).round() as u8, (c.b.clamp(0.0, 1.0) * 255.0).round() as u8))
}

fn cmd_set_paint_color(st: &mut AppState, req: &JsonVal) -> String {
    if let Some(c) = req.get_vec3("color") {
        st.paint_color = Color::rgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0));
    } else if let Some(hex) = req.get_str("hex") {
        let clean = hex.trim().trim_start_matches('#');
        if clean.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&clean[0..2], 16),
                u8::from_str_radix(&clean[2..4], 16),
                u8::from_str_radix(&clean[4..6], 16),
            ) {
                st.paint_color = Color::rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
            }
        }
    }
    let c = st.paint_color;
    ok_json(format!("\"color\":[{:.4},{:.4},{:.4}]", c.r, c.g, c.b))
}

pub fn execute_json_command(raw: &str) -> String {
    let req = match JsonVal::parse(raw) {
        Ok(v) => v,
        Err(e) => return err_json(&format!("JSON parse error: {}", e)),
    };
    let cmd = match req.get_str("cmd") {
        Some(c) => c.to_ascii_lowercase(),
        None => return err_json("Missing 'cmd' field"),
    };

    let mut st = state().lock().unwrap();
    match cmd.as_str() {
        "create_mesh" => cmd_create_mesh(&mut st, &req),
        "create_loft" => cmd_create_loft(&mut st, &req),
        "create_lathe" => cmd_create_lathe(&mut st, &req),
        "create_sweep" => cmd_create_sweep(&mut st, &req),
        "create_extrude_2d" => cmd_create_extrude_2d(&mut st, &req),
        "boolean_op" => cmd_boolean_op(&mut st, &req),
        "modifier" => cmd_modifier(&mut st, &req),
        "set_material_ex" => cmd_set_material_ex(&mut st, &req),
        "edit_elements" => cmd_edit_elements(&mut st, &req),
        "sculpt_dab" => cmd_sculpt_dab(&mut st, &req),
        "set_camera_exact" => cmd_set_camera_exact(&mut st, &req),
        "paint_uv" => cmd_paint_uv(&mut st, &req),
        "voxel_ops" => cmd_voxel_ops(&mut st, &req),
        "create_sdf_sculpt" => cmd_create_sdf_sculpt(&mut st, &req),
        "inspect_bounds" => cmd_inspect_bounds(&mut st, &req),
        "frame_scene" => cmd_frame_scene(&mut st, &req),
        "set_parent" => cmd_set_parent(&mut st, &req),
        "create_group" => cmd_create_group(&mut st, &req),
        "group_selected" => cmd_group_selected(&mut st, &req),
        "ungroup" => cmd_ungroup(&mut st, &req),
        "add_camera" => cmd_add_camera(&mut st, &req),
        "add_light" => cmd_add_light(&mut st, &req),
        "set_camera_pov" => cmd_set_camera_pov(&mut st, &req),
        "set_texture_image" => cmd_set_texture_image(&mut st, &req),
        "texture_get_settings" => cmd_texture_get_settings(&mut st, &req),
        "texture_update" => cmd_texture_update(&mut st, &req),
        "texture_node" => cmd_texture_node(&mut st, &req),
        "texture_image_op" => cmd_texture_image_op(&mut st, &req),
        "uv_edit" | "uv_edit_pro" => cmd_uv_edit(&mut st, &req),
        "paint_faces" => cmd_paint_faces(&mut st, &req),
        "mcp_extra_tools" => cmd_mcp_extra_tools(),
        "set_ai_watch" => cmd_set_ai_watch(&mut st, &req),
        "flush_tweens" => cmd_flush_tweens(&mut st),
        "ai_focus" => cmd_ai_focus(&mut st, &req),
        "set_keyframe_curve" => cmd_set_keyframe_curve(&mut st, &req),
        "set_keyframe_value" => cmd_set_keyframe_value(&mut st, &req),
        "set_physics" => cmd_set_physics(&mut st, &req),
        "physics_control" => cmd_physics_control(&mut st, &req),
        "vfx_get_state" => cmd_vfx_get_state(&mut st),
        "vfx_update" => cmd_vfx_update(&mut st, &req),
        "vfx_set_texture" => cmd_vfx_set_texture(&mut st, &req),
        "get_paint_color" => cmd_get_paint_color(&st),
        "set_paint_color" => cmd_set_paint_color(&mut st, &req),
        other => err_json(&format!("Unknown native cmd '{}'", other)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn forgemesh_exec_json(cmd_json: *const c_char) -> *mut c_char {
    let raw = if cmd_json.is_null() {
        ""
    } else {
        CStr::from_ptr(cmd_json).to_str().unwrap_or("")
    };
    let res = execute_json_command(raw);
    CString::new(res)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"null byte\"}").unwrap())
        .into_raw()
}

#[cfg(test)]
mod v61_paint_and_mcp_tests {
    use super::*;

    #[test]
    fn test_edit_mode_paint_faces_and_mcp_extra_tools() {
        let extra = execute_json_command(r#"{"cmd":"mcp_extra_tools"}"#);
        let parsed = JsonVal::parse(&extra).expect("mcp_extra_tools must be valid JSON");
        let tools = parsed.get("tools").and_then(|v| v.as_arr()).expect("tools array");
        assert_eq!(tools.len(), 15);
        let names: Vec<&str> = tools.iter().filter_map(|t| t.get_str("name")).collect();
        for req_name in [
            "paint_faces", "texture_get_settings", "texture_update", "texture_node",
            "texture_image_op", "uv_edit_pro", "create_group", "group_selected",
            "ungroup", "set_physics", "physics_control", "vfx_get_state",
            "vfx_update", "vfx_set_texture", "set_keyframe_curve",
        ] {
            assert!(names.contains(&req_name), "missing MCP tool {}", req_name);
        }

        let r_fill = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"fill_faces","faces":[0],"color":[1.0,0.0,0.0],"sharp_edges":true}"#
        );
        assert!(r_fill.contains("\"ok\":true"), "fill_faces failed: {}", r_fill);

        let r_eye = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"eyedropper","seed_face":0}"#
        );
        assert!(r_eye.contains("\"ok\":true") && r_eye.contains("1.0000"), "eyedropper failed: {}", r_eye);

        let r_eye1 = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"eyedropper","seed_face":1}"#
        );
        assert!(r_eye1.contains("1.0000,1.0000,1.0000"), "face 1 bled color: {}", r_eye1);

        let r_bucket = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"bucket_flood","seed_face":1,"color":[0.0,0.5,1.0]}"#
        );
        assert!(r_bucket.contains("\"ok\":true"), "bucket_flood failed: {}", r_bucket);

        let r_brush = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"brush","center":[0.0,0.8,0.0],"radius":1.5,"color":[0.2,0.9,0.3]}"#
        );
        assert!(r_brush.contains("\"ok\":true"), "brush failed: {}", r_brush);

        let r_smudge = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"smudge","center":[0.0,0.8,0.0],"radius":1.5}"#
        );
        assert!(r_smudge.contains("\"ok\":true"), "smudge failed: {}", r_smudge);

        let r_grad = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"gradient","color":[1.0,0.8,0.2],"color_b":[0.1,0.1,0.4],"axis":"y"}"#
        );
        assert!(r_grad.contains("\"ok\":true"), "gradient failed: {}", r_grad);

        let r_erase = execute_json_command(
            r#"{"cmd":"paint_faces","operation":"erase","faces":[0]}"#
        );
        assert!(r_erase.contains("\"ok\":true"), "erase failed: {}", r_erase);
    }
}
