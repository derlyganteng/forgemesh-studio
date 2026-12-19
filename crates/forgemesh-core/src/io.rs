//! 3D File I/O with FULL ANIMATION EXPORT:
//! - Animated Binary glTF 2.0 (.glb) with real `animations` channels & samplers (translation/rotation/scale).
//! - Animated Autodesk FBX 7.4 ASCII (.fbx) with `AnimationStack`, `AnimationLayer`, `AnimationCurveNode`, and `AnimationCurve`.
//! - Animated Pixar/Blender USD ASCII (.usda) with `timeSamples` per object.
//! - Wavefront (.obj + .mtl) and Binary (.stl).

use crate::anim::euler_deg_to_quat;
use crate::math::Vec3;
use crate::mesh::Mesh;
use crate::scene::Scene;
pub use crate::io_import::{import_model, ImportedModel, ImportedPart, SUPPORTED_EXTENSIONS};

/// Exports the entire visible scene to Wavefront OBJ format.
pub fn export_obj(scene: &Scene, mtl_filename: Option<&str>) -> String {
    let mut out = String::from("# Exported by ForgeMesh Studio (Pure Rust)\n");
    if let Some(mtl) = mtl_filename {
        out.push_str(&format!("mtllib {}\n", mtl));
    }
    let mut v_offset = 1usize;
    let mut vn_offset = 1usize;

    for obj in &scene.objects {
        if !obj.visible || !obj.is_renderable_mesh() { continue; }
        let wm = scene.object_world_mesh(obj, None);
        let normals = wm.compute_vertex_normals();
        out.push_str(&format!("o {}\n", obj.name.replace(' ', "_")));
        out.push_str(&format!("usemtl {}\n", obj.material.name.replace(' ', "_")));
        for v in &wm.vertices {
            out.push_str(&format!("v {:.6} {:.6} {:.6}\n", v.x, v.y, v.z));
        }
        for n in &normals {
            out.push_str(&format!("vn {:.6} {:.6} {:.6}\n", n.x, n.y, n.z));
        }
        for face in &wm.faces {
            if face.len() < 3 { continue; }
            out.push('f');
            for &vi in face {
                let v_i = v_offset + vi;
                let n_i = vn_offset + vi;
                out.push_str(&format!(" {}//{}", v_i, n_i));
            }
            out.push('\n');
        }
        v_offset += wm.vertices.len();
        vn_offset += normals.len();
    }
    out
}

/// Exports accompanying Wavefront MTL material definitions.
pub fn export_mtl(scene: &Scene) -> String {
    let mut out = String::from("# ForgeMesh Studio Materials\n");
    for obj in &scene.objects {
        let m = &obj.material;
        out.push_str(&format!("newmtl {}\n", m.name.replace(' ', "_")));
        out.push_str(&format!("Kd {:.4} {:.4} {:.4}\n", m.base_color.r, m.base_color.g, m.base_color.b));
        out.push_str(&format!("Pr {:.4}\nPm {:.4}\n\n", m.roughness, m.metallic));
    }
    out
}

/// Imports a Wavefront OBJ string into a `Mesh`.
pub fn import_obj(src: &str) -> Result<Mesh, String> {
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for line in src.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("v ") {
            let nums: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            if nums.len() >= 3 {
                verts.push(Vec3::new(nums[0], nums[1], nums[2]));
            }
        } else if let Some(rest) = l.strip_prefix("f ") {
            let mut face = Vec::new();
            for tok in rest.split_whitespace() {
                if let Some(first) = tok.split('/').next() {
                    if let Ok(idx) = first.parse::<isize>() {
                        let vi = if idx > 0 {
                            (idx - 1) as usize
                        } else {
                            (verts.len() as isize + idx) as usize
                        };
                        if vi < verts.len() {
                            face.push(vi);
                        }
                    }
                }
            }
            if face.len() >= 3 {
                faces.push(face);
            }
        }
    }
    if verts.is_empty() {
        return Err("OBJ contained no vertices".to_string());
    }
    Ok(Mesh::new(verts, faces))
}

/// Exports the visible scene to Binary STL (ready for 3D printing / slicers).
pub fn export_stl_binary(scene: &Scene) -> Vec<u8> {
    let mut all_tris: Vec<(Vec3, Vec3, Vec3)> = Vec::new();
    for obj in &scene.objects {
        if !obj.visible || !obj.is_renderable_mesh() { continue; }
        let wm = scene.object_world_mesh(obj, None);
        for [a, b, c] in wm.triangulate() {
            all_tris.push((wm.vertices[a], wm.vertices[b], wm.vertices[c]));
        }
    }
    let mut bytes = Vec::with_capacity(84 + all_tris.len() * 50);
    let mut header = [0u8; 80];
    let tag = b"ForgeMesh Studio Binary STL";
    header[..tag.len()].copy_from_slice(tag);
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&(all_tris.len() as u32).to_le_bytes());

    for (v0, v1, v2) in all_tris {
        let n = (v1 - v0).cross(v2 - v0).normalize();
        for p in [n, v0, v1, v2] {
            bytes.extend_from_slice(&p.x.to_le_bytes());
            bytes.extend_from_slice(&p.y.to_le_bytes());
            bytes.extend_from_slice(&p.z.to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
    }
    bytes
}

/// Exports the visible scene to a self-contained binary glTF 2.0 (.glb) file
/// WITH REAL KEYFRAME ANIMATIONS (translation, quaternion rotation, scale channels & samplers)!
/// Compatible with Blender, Godot 4, Roblox Studio, Unity, and Three.js.
pub fn export_glb(scene: &Scene) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes_json = Vec::new();
    let mut materials_json = Vec::new();
    let mut nodes_json = Vec::new();
    let mut anim_channels = Vec::new();
    let mut anim_samplers = Vec::new();

    let pad4 = |buf: &mut Vec<u8>| {
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
    };

    let fps = scene.timeline.fps.max(1.0);
    let start_f = scene.timeline.start_frame;

    for obj in &scene.objects {
        if !obj.visible || !obj.is_renderable_mesh() { continue; }
        let local_m = &obj.mesh;
        let normals = local_m.compute_vertex_normals();
        let tris = local_m.triangulate();
        if tris.is_empty() { continue; }

        let mesh_idx = meshes_json.len();
        let mat_idx = materials_json.len();
        let node_idx = nodes_json.len();

        let m = &obj.material;
        materials_json.push(format!(
            r#"{{"name":"{}","pbrMetallicRoughness":{{"baseColorFactor":[{:.4},{:.4},{:.4},{:.4}],"metallicFactor":{:.4},"roughnessFactor":{:.4}}}}}"#,
            escape_json(&m.name),
            m.base_color.r, m.base_color.g, m.base_color.b, m.base_color.a,
            m.metallic, m.roughness
        ));

        // 1. Local Positions (VEC3 f32)
        pad4(&mut bin);
        let pos_offset = bin.len();
        let b = local_m.bounds();
        for v in &local_m.vertices {
            bin.extend_from_slice(&v.x.to_le_bytes());
            bin.extend_from_slice(&v.y.to_le_bytes());
            bin.extend_from_slice(&v.z.to_le_bytes());
        }
        let pos_len = bin.len() - pos_offset;
        let bv_pos = buffer_views.len();
        buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}}"#, pos_offset, pos_len));
        let acc_pos = accessors.len();
        accessors.push(format!(
            r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3","min":[{:.6},{:.6},{:.6}],"max":[{:.6},{:.6},{:.6}]}}"#,
            bv_pos, local_m.vertices.len(), b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z
        ));

        // 2. Normals (VEC3 f32)
        pad4(&mut bin);
        let norm_offset = bin.len();
        for n in &normals {
            bin.extend_from_slice(&n.x.to_le_bytes());
            bin.extend_from_slice(&n.y.to_le_bytes());
            bin.extend_from_slice(&n.z.to_le_bytes());
        }
        let norm_len = bin.len() - norm_offset;
        let bv_norm = buffer_views.len();
        buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}}"#, norm_offset, norm_len));
        let acc_norm = accessors.len();
        accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"}}"#, bv_norm, normals.len()));

        // 3. Vertex Colors (VEC4 f32)
        pad4(&mut bin);
        let col_offset = bin.len();
        for i in 0..local_m.vertices.len() {
            let c = local_m.colors.get(i).copied().unwrap_or(crate::math::Color::WHITE);
            bin.extend_from_slice(&c.r.to_le_bytes());
            bin.extend_from_slice(&c.g.to_le_bytes());
            bin.extend_from_slice(&c.b.to_le_bytes());
            bin.extend_from_slice(&c.a.to_le_bytes());
        }
        let col_len = bin.len() - col_offset;
        let bv_col = buffer_views.len();
        buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}}"#, col_offset, col_len));
        let acc_col = accessors.len();
        accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC4"}}"#, bv_col, local_m.vertices.len()));

        // 4. Triangle Indices (SCALAR u32)
        pad4(&mut bin);
        let idx_offset = bin.len();
        for [i0, i1, i2] in &tris {
            bin.extend_from_slice(&(*i0 as u32).to_le_bytes());
            bin.extend_from_slice(&(*i1 as u32).to_le_bytes());
            bin.extend_from_slice(&(*i2 as u32).to_le_bytes());
        }
        let idx_len = bin.len() - idx_offset;
        let bv_idx = buffer_views.len();
        buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34963}}"#, idx_offset, idx_len));
        let acc_idx = accessors.len();
        accessors.push(format!(r#"{{"bufferView":{},"componentType":5125,"count":{},"type":"SCALAR"}}"#, bv_idx, tris.len() * 3));

        meshes_json.push(format!(
            r#"{{"name":"{}","primitives":[{{"attributes":{{"POSITION":{},"NORMAL":{},"COLOR_0":{}}},"indices":{},"material":{}}}]}}"#,
            escape_json(&obj.name), acc_pos, acc_norm, acc_col, acc_idx, mat_idx
        ));

        let p = obj.transform.position;
        let q = euler_deg_to_quat(obj.transform.rotation_deg);
        let s = obj.transform.scale;
        nodes_json.push(format!(
            r#"{{"name":"{}","mesh":{},"translation":[{:.6},{:.6},{:.6}],"rotation":[{:.6},{:.6},{:.6},{:.6}],"scale":[{:.6},{:.6},{:.6}]}}"#,
            escape_json(&obj.name), mesh_idx, p.x, p.y, p.z, q[0], q[1], q[2], q[3], s.x, s.y, s.z
        ));

        // 5. Real glTF 2.0 Keyframe Animation Channels (Translation, Rotation Quat, Scale)
        if obj.anim_track.keyframes.len() >= 2 {
            let f_min = obj.anim_track.keyframes.first().unwrap().frame;
            let f_max = obj.anim_track.keyframes.last().unwrap().frame;
            let mut sample_frames: Vec<i32> = Vec::new();
            let step = if (f_max - f_min) > 120 { 2 } else { 1 };
            let mut f = f_min;
            while f < f_max {
                sample_frames.push(f);
                f += step;
            }
            sample_frames.push(f_max);

            let count = sample_frames.len();
            let mut t_min = f32::INFINITY;
            let mut t_max = f32::NEG_INFINITY;

            // Time input accessor (SCALAR f32 seconds)
            pad4(&mut bin);
            let time_off = bin.len();
            for &fr in &sample_frames {
                let sec = ((fr - start_f).max(0) as f32) / fps;
                t_min = t_min.min(sec);
                t_max = t_max.max(sec);
                bin.extend_from_slice(&sec.to_le_bytes());
            }
            let bv_time = buffer_views.len();
            buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, time_off, bin.len() - time_off));
            let acc_time = accessors.len();
            accessors.push(format!(
                r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"SCALAR","min":[{:.6}],"max":[{:.6}]}}"#,
                bv_time, count, t_min, t_max
            ));

            // Translation output (VEC3)
            pad4(&mut bin);
            let tr_off = bin.len();
            for &fr in &sample_frames {
                let tr = obj.anim_track.sample(fr as f32).unwrap_or_else(|| obj.transform.clone());
                bin.extend_from_slice(&tr.position.x.to_le_bytes());
                bin.extend_from_slice(&tr.position.y.to_le_bytes());
                bin.extend_from_slice(&tr.position.z.to_le_bytes());
            }
            let bv_tr = buffer_views.len();
            buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, tr_off, bin.len() - tr_off));
            let acc_tr = accessors.len();
            accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"}}"#, bv_tr, count));

            // Rotation output (VEC4 quaternion)
            pad4(&mut bin);
            let rot_off = bin.len();
            for &fr in &sample_frames {
                let tr = obj.anim_track.sample(fr as f32).unwrap_or_else(|| obj.transform.clone());
                let qf = euler_deg_to_quat(tr.rotation_deg);
                for comp in qf { bin.extend_from_slice(&comp.to_le_bytes()); }
            }
            let bv_rot = buffer_views.len();
            buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, rot_off, bin.len() - rot_off));
            let acc_rot = accessors.len();
            accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC4"}}"#, bv_rot, count));

            // Scale output (VEC3)
            pad4(&mut bin);
            let sc_off = bin.len();
            for &fr in &sample_frames {
                let tr = obj.anim_track.sample(fr as f32).unwrap_or_else(|| obj.transform.clone());
                bin.extend_from_slice(&tr.scale.x.to_le_bytes());
                bin.extend_from_slice(&tr.scale.y.to_le_bytes());
                bin.extend_from_slice(&tr.scale.z.to_le_bytes());
            }
            let bv_sc = buffer_views.len();
            buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, sc_off, bin.len() - sc_off));
            let acc_sc = accessors.len();
            accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"}}"#, bv_sc, count));

            let s_tr = anim_samplers.len();
            anim_samplers.push(format!(r#"{{"input":{},"interpolation":"LINEAR","output":{}}}"#, acc_time, acc_tr));
            anim_channels.push(format!(r#"{{"sampler":{},"target":{{"node":{},"path":"translation"}}}}"#, s_tr, node_idx));

            let s_rot = anim_samplers.len();
            anim_samplers.push(format!(r#"{{"input":{},"interpolation":"LINEAR","output":{}}}"#, acc_time, acc_rot));
            anim_channels.push(format!(r#"{{"sampler":{},"target":{{"node":{},"path":"rotation"}}}}"#, s_rot, node_idx));

            let s_sc = anim_samplers.len();
            anim_samplers.push(format!(r#"{{"input":{},"interpolation":"LINEAR","output":{}}}"#, acc_time, acc_sc));
            anim_channels.push(format!(r#"{{"sampler":{},"target":{{"node":{},"path":"scale"}}}}"#, s_sc, node_idx));
        }
    }

    pad4(&mut bin);
    let node_indices: Vec<String> = (0..nodes_json.len()).map(|i| i.to_string()).collect();
    let anim_block = if !anim_channels.is_empty() {
        format!(
            r#","animations":[{{"name":"ForgeMesh_Film","channels":[{}],"samplers":[{}]}}]"#,
            anim_channels.join(","),
            anim_samplers.join(",")
        )
    } else {
        String::new()
    };

    let mut json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"ForgeMesh Studio Rust v1.3.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"materials":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]{}}}"#,
        node_indices.join(","),
        nodes_json.join(","),
        meshes_json.join(","),
        materials_json.join(","),
        accessors.join(","),
        buffer_views.join(","),
        bin.len(),
        anim_block
    );
    while json.len() % 4 != 0 { json.push(' '); }

    let total_len = 12 + 8 + json.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    glb.extend_from_slice(json.as_bytes());
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    glb
}

/// Exports the visible scene AND ALL KEYFRAME ANIMATION CURVES to Autodesk FBX 7.4 ASCII (.fbx).
/// Directly importable in Blender, Unity, Unreal Engine, and Roblox Studio!
pub fn export_fbx_ascii(scene: &Scene) -> String {
    const FBX_TICKS_PER_SEC: i64 = 46_186_158_000;
    let fps = scene.timeline.fps.max(1.0) as f64;
    let start_f = scene.timeline.start_frame;
    let end_f = scene.timeline.end_frame.max(start_f + 1);
    let stop_ticks = (((end_f - start_f) as f64 / fps) * FBX_TICKS_PER_SEC as f64) as i64;

    let mut out = String::new();
    out.push_str("; FBX 7.4.0 project file\n; Exported by ForgeMesh Studio (Pure Rust Film Animator)\n\n");
    out.push_str("FBXHeaderExtension:  {\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n\tCreator: \"ForgeMesh Studio v1.3.0\"\n}\n\n");
    out.push_str("GlobalSettings:  {\n\tVersion: 1000\n\tProperties70:  {\n");
    out.push_str("\t\tP: \"UpAxis\", \"int\", \"Integer\", \"\",1\n");
    out.push_str("\t\tP: \"FrontAxis\", \"int\", \"Integer\", \"\",2\n");
    out.push_str("\t\tP: \"CoordAxis\", \"int\", \"Integer\", \"\",0\n");
    out.push_str(&format!("\t\tP: \"TimeSpanStart\", \"KTime\", \"Time\", \"\",0\n\t\tP: \"TimeSpanStop\", \"KTime\", \"Time\", \"\",{}\n", stop_ticks));
    out.push_str(&format!("\t\tP: \"CustomFrameRate\", \"double\", \"Number\", \"\",{:.2}\n", fps));
    out.push_str("\t}\n}\n\n");

    let mut objects = String::new();
    let mut conns = String::new();
    let mut next_uid: i64 = 100_000;
    let mut alloc_id = || { next_uid += 1; next_uid };

    let stack_id = alloc_id();
    let layer_id = alloc_id();
    objects.push_str(&format!(
        "\tAnimationStack: {}, \"AnimStack::ForgeMesh_Film\", \"\" {{\n\t\tProperties70:  {{\n\t\t\tP: \"LocalStop\", \"KTime\", \"Time\", \"\",{}\n\t\t\tP: \"ReferenceStop\", \"KTime\", \"Time\", \"\",{}\n\t\t}}\n\t}}\n",
        stack_id, stop_ticks, stop_ticks
    ));
    objects.push_str(&format!("\tAnimationLayer: {}, \"AnimLayer::BaseLayer\", \"\" {{}}\n", layer_id));
    conns.push_str(&format!("\tC: \"OO\",{},{}\n", layer_id, stack_id));

    for obj in &scene.objects {
        if !obj.visible || !obj.is_renderable_mesh() { continue; }
        let geo_id = alloc_id();
        let mdl_id = alloc_id();
        let clean_name = obj.name.replace('"', "_");

        // Geometry
        let mut verts_s = Vec::with_capacity(obj.mesh.vertices.len() * 3);
        for v in &obj.mesh.vertices {
            verts_s.push(format!("{:.5}", v.x));
            verts_s.push(format!("{:.5}", v.y));
            verts_s.push(format!("{:.5}", v.z));
        }
        let mut poly_idx = Vec::new();
        for f in &obj.mesh.faces {
            if f.len() < 3 { continue; }
            for (k, &vi) in f.iter().enumerate() {
                if k + 1 == f.len() {
                    poly_idx.push(format!("{}", -(vi as i64) - 1));
                } else {
                    poly_idx.push(format!("{}", vi));
                }
            }
        }
        objects.push_str(&format!(
            "\tGeometry: {}, \"Geometry::{}\", \"Mesh\" {{\n\t\tVertices: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tPolygonVertexIndex: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tGeometryVersion: 124\n\t}}\n",
            geo_id, clean_name, verts_s.len(), verts_s.join(","), poly_idx.len(), poly_idx.join(",")
        ));

        // Model Node
        let p = obj.transform.position;
        let r = obj.transform.rotation_deg;
        let s = obj.transform.scale;
        objects.push_str(&format!(
            "\tModel: {}, \"Model::{}\", \"Mesh\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{\n\t\t\tP: \"Lcl Translation\", \"Lcl Translation\", \"\", \"A\",{:.5},{:.5},{:.5}\n\t\t\tP: \"Lcl Rotation\", \"Lcl Rotation\", \"\", \"A\",{:.5},{:.5},{:.5}\n\t\t\tP: \"Lcl Scaling\", \"Lcl Scaling\", \"\", \"A\",{:.5},{:.5},{:.5}\n\t\t}}\n\t\tShading: T\n\t}}\n",
            mdl_id, clean_name, p.x, p.y, p.z, r.x, r.y, r.z, s.x, s.y, s.z
        ));
        conns.push_str(&format!("\tC: \"OO\",{},0\n", mdl_id));
        conns.push_str(&format!("\tC: \"OO\",{},{}\n", geo_id, mdl_id));

        // Animation Curves (Translation, Rotation, Scaling)
        if obj.anim_track.keyframes.len() >= 2 {
            let kfs = &obj.anim_track.keyframes;
            let times: Vec<String> = kfs.iter().map(|k| {
                let ticks = (((k.frame - start_f).max(0) as f64 / fps) * FBX_TICKS_PER_SEC as f64) as i64;
                ticks.to_string()
            }).collect();
            let times_csv = times.join(",");

            let channels: [(&str, &str, Vec<[f32; 3]>); 3] = [
                ("T", "Lcl Translation", kfs.iter().map(|k| [k.position.x, k.position.y, k.position.z]).collect()),
                ("R", "Lcl Rotation", kfs.iter().map(|k| [k.rotation_deg.x, k.rotation_deg.y, k.rotation_deg.z]).collect()),
                ("S", "Lcl Scaling", kfs.iter().map(|k| [k.scale.x, k.scale.y, k.scale.z]).collect()),
            ];
            for (short_tag, prop_name, vals) in channels {
                let cn_id = alloc_id();
                objects.push_str(&format!(
                    "\tAnimationCurveNode: {}, \"AnimCurveNode::{}\", \"\" {{\n\t\tProperties70:  {{\n\t\t\tP: \"d|X\", \"Number\", \"\", \"A\",{:.5}\n\t\t\tP: \"d|Y\", \"Number\", \"\", \"A\",{:.5}\n\t\t\tP: \"d|Z\", \"Number\", \"\", \"A\",{:.5}\n\t\t}}\n\t}}\n",
                    cn_id, short_tag, vals[0][0], vals[0][1], vals[0][2]
                ));
                conns.push_str(&format!("\tC: \"OO\",{},{}\n", cn_id, layer_id));
                conns.push_str(&format!("\tC: \"OP\",{},{},\"{}\"\n", cn_id, mdl_id, prop_name));

                for (axis_i, axis_lbl) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
                    let c_id = alloc_id();
                    let v_csv: Vec<String> = vals.iter().map(|v| format!("{:.5}", v[axis_i])).collect();
                    objects.push_str(&format!(
                        "\tAnimationCurve: {}, \"AnimCurve::\", \"\" {{\n\t\tDefault: 0\n\t\tKeyVer: 4008\n\t\tKeyTime: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tKeyValueFloat: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t}}\n",
                        c_id, times.len(), times_csv, v_csv.len(), v_csv.join(",")
                    ));
                    conns.push_str(&format!("\tC: \"OP\",{},{},\"{}\"\n", c_id, cn_id, axis_lbl));
                }
            }
        }
    }

    out.push_str("Objects:  {\n");
    out.push_str(&objects);
    out.push_str("}\n\nConnections:  {\n");
    out.push_str(&conns);
    out.push_str("}\n");
    out
}

/// Exports the visible scene & animated keyframe tracks to Pixar/Blender Universal Scene Description (.usda).
pub fn export_usda(scene: &Scene) -> String {
    let mut out = String::new();
    out.push_str("#usda 1.0\n(\n");
    out.push_str(&format!("    startTimeCode = {}\n", scene.timeline.start_frame));
    out.push_str(&format!("    endTimeCode = {}\n", scene.timeline.end_frame));
    out.push_str(&format!("    framesPerSecond = {:.2}\n", scene.timeline.fps));
    out.push_str("    upAxis = \"Y\"\n)\n\ndef Xform \"World\"\n{\n");

    for obj in &scene.objects {
        if !obj.visible || !obj.is_renderable_mesh() { continue; }
        let safe = obj.name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect::<String>();
        let counts: Vec<String> = obj.mesh.faces.iter().map(|f| f.len().to_string()).collect();
        let indices: Vec<String> = obj.mesh.faces.iter().flat_map(|f| f.iter().map(|i| i.to_string())).collect();
        let pts: Vec<String> = obj.mesh.vertices.iter().map(|v| format!("({:.4}, {:.4}, {:.4})", v.x, v.y, v.z)).collect();

        out.push_str(&format!("    def Mesh \"{}\"\n    {{\n", safe));
        out.push_str(&format!("        int[] faceVertexCounts = [{}]\n", counts.join(", ")));
        out.push_str(&format!("        int[] faceVertexIndices = [{}]\n", indices.join(", ")));
        out.push_str(&format!("        point3f[] points = [{}]\n", pts.join(", ")));
        out.push_str("        uniform token[] xformOpOrder = [\"xformOp:translate\", \"xformOp:rotateXYZ\", \"xformOp:scale\"]\n");
        if obj.anim_track.keyframes.len() >= 2 {
            let t_samples: Vec<String> = obj.anim_track.keyframes.iter()
                .map(|k| format!("{}: ({:.4}, {:.4}, {:.4})", k.frame, k.position.x, k.position.y, k.position.z)).collect();
            let r_samples: Vec<String> = obj.anim_track.keyframes.iter()
                .map(|k| format!("{}: ({:.3}, {:.3}, {:.3})", k.frame, k.rotation_deg.x, k.rotation_deg.y, k.rotation_deg.z)).collect();
            let s_samples: Vec<String> = obj.anim_track.keyframes.iter()
                .map(|k| format!("{}: ({:.4}, {:.4}, {:.4})", k.frame, k.scale.x, k.scale.y, k.scale.z)).collect();
            out.push_str(&format!("        double3 xformOp:translate.timeSamples = {{ {} }}\n", t_samples.join(", ")));
            out.push_str(&format!("        float3 xformOp:rotateXYZ.timeSamples = {{ {} }}\n", r_samples.join(", ")));
            out.push_str(&format!("        float3 xformOp:scale.timeSamples = {{ {} }}\n", s_samples.join(", ")));
        } else {
            let p = obj.transform.position;
            let r = obj.transform.rotation_deg;
            let s = obj.transform.scale;
            out.push_str(&format!("        double3 xformOp:translate = ({:.4}, {:.4}, {:.4})\n", p.x, p.y, p.z));
            out.push_str(&format!("        float3 xformOp:rotateXYZ = ({:.3}, {:.3}, {:.3})\n", r.x, r.y, r.z));
            out.push_str(&format!("        float3 xformOp:scale = ({:.4}, {:.4}, {:.4})\n", s.x, s.y, s.z));
        }
        out.push_str("    }\n");
    }
    out.push_str("}\n");
    out
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
