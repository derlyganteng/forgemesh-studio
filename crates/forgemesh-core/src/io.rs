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

/// Exports the visible scene to a universal, self-contained binary glTF 2.0 (.glb) file:
/// - Meshes with POSITION, NORMAL, TEXCOORD_0 (with TextureSettings UV transform), COLOR_0 (vertex paint),
///   and JOINTS_0 / WEIGHTS_0 when rigged.
/// - Embedded RGBA PNG textures (`images`, `textures`, `samplers`, `baseColorTexture`) + PBR metallic/roughness/emissive.
/// - Full glTF 2.0 `skins` with `inverseBindMatrices` and hierarchical joint nodes.
/// - Real Explorer parent-child hierarchy (`children`), including `ObjectKind::Group` nodes.
/// - Both object keyframe animations (translation/rotation/scale) and skeletal bone `AnimationClip` channels.
/// Directly importable in Roblox Studio 3D Importer, Blender, Unity, Unreal Engine, Godot 4, and Three.js.
pub fn export_glb(scene: &Scene) -> Vec<u8> {
    use crate::material::{TextureInterpolation, TextureWrapMode};
    use crate::render::{encode_png, Framebuffer};
    use crate::scene::ObjectKind;
    use std::collections::HashMap;

    struct GlbNode {
        name: String,
        mesh: Option<usize>,
        skin: Option<usize>,
        translation: [f32; 3],
        rotation: [f32; 4],
        scale: [f32; 3],
        children: Vec<usize>,
    }

    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<String> = Vec::new();
    let mut accessors: Vec<String> = Vec::new();
    let mut meshes_json: Vec<String> = Vec::new();
    let mut materials_json: Vec<String> = Vec::new();
    let mut images_json: Vec<String> = Vec::new();
    let mut samplers_json: Vec<String> = Vec::new();
    let mut textures_json: Vec<String> = Vec::new();
    let mut skins_json: Vec<String> = Vec::new();
    let mut nodes: Vec<GlbNode> = Vec::new();
    let mut obj_id_to_node: HashMap<u64, usize> = HashMap::new();
    let mut animations_json: Vec<String> = Vec::new();
    let mut film_channels: Vec<String> = Vec::new();
    let mut film_samplers: Vec<String> = Vec::new();
    let mut root_nodes: Vec<usize> = Vec::new();

    let pad4 = |buf: &mut Vec<u8>| {
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
    };

    let fps = scene.timeline.fps.max(1.0);
    let start_f = scene.timeline.start_frame;

    let mut pending_parents: Vec<(usize, u64)> = Vec::new();
    let mut pending_joint_roots: Vec<(Vec<usize>, Option<u64>)> = Vec::new();

    for obj in &scene.objects {
        if !scene.is_effectively_visible(obj.id) {
            continue;
        }
        let p = obj.transform.position;
        let q = euler_deg_to_quat(obj.transform.rotation_deg);
        let s = obj.transform.scale;

        if matches!(obj.kind, ObjectKind::Group) {
            let node_idx = nodes.len();
            nodes.push(GlbNode {
                name: obj.name.clone(),
                mesh: None,
                skin: None,
                translation: [p.x, p.y, p.z],
                rotation: q,
                scale: [s.x, s.y, s.z],
                children: Vec::new(),
            });
            obj_id_to_node.insert(obj.id, node_idx);
            if let Some(pid) = obj.parent_id {
                pending_parents.push((node_idx, pid));
            } else {
                root_nodes.push(node_idx);
            }
            continue;
        }

        if !obj.is_renderable_mesh() {
            continue;
        }
        let local_m = &obj.mesh;
        let normals = local_m.compute_vertex_normals();
        let tris = local_m.triangulate();
        if tris.is_empty() {
            continue;
        }

        let mesh_idx = meshes_json.len();
        let mat_idx = materials_json.len();

        let has_tex_pixels = obj.has_custom_texture
            || obj.texture.pixels.iter().any(|c| {
                (c.r - 1.0).abs() > 0.01
                    || (c.g - 1.0).abs() > 0.01
                    || (c.b - 1.0).abs() > 0.01
                    || (c.a - 1.0).abs() > 0.01
            });

        let base_tex_idx: Option<usize> = if has_tex_pixels && obj.texture.width > 0 && obj.texture.height > 0 {
            let mut fb = Framebuffer::new(obj.texture.width, obj.texture.height);
            for (i, c) in obj.texture.pixels.iter().enumerate() {
                if i < fb.pixels.len() {
                    fb.pixels[i] = [
                        (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (c.a.clamp(0.0, 1.0) * 255.0).round() as u8,
                    ];
                }
            }
            let png_bytes = encode_png(&fb);
            pad4(&mut bin);
            let img_off = bin.len();
            bin.extend_from_slice(&png_bytes);
            let bv_img = buffer_views.len();
            buffer_views.push(format!(
                r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
                img_off,
                png_bytes.len()
            ));
            let img_idx = images_json.len();
            images_json.push(format!(
                r#"{{"bufferView":{},"mimeType":"image/png","name":"{}_tex"}}"#,
                bv_img,
                escape_json(&obj.name)
            ));
            let gl_wrap = match obj.tex_settings.wrap_mode {
                TextureWrapMode::Mirror => 33648,
                TextureWrapMode::Clip | TextureWrapMode::Extend | TextureWrapMode::Stretch => 33071,
                TextureWrapMode::Repeat | TextureWrapMode::Tile => 10497,
            };
            let (mag_f, min_f) = match obj.tex_settings.interpolation {
                TextureInterpolation::Closest => (9728, 9728),
                TextureInterpolation::Linear | TextureInterpolation::Cubic => (9729, 9987),
            };
            let samp_idx = samplers_json.len();
            samplers_json.push(format!(
                r#"{{"magFilter":{},"minFilter":{},"wrapS":{},"wrapT":{}}}"#,
                mag_f, min_f, gl_wrap, gl_wrap
            ));
            let tex_idx = textures_json.len();
            textures_json.push(format!(
                r#"{{"sampler":{},"source":{}}}"#,
                samp_idx, img_idx
            ));
            Some(tex_idx)
        } else {
            None
        };

        let m = &obj.material;
        let mut pbr_fields = format!(
            r#""baseColorFactor":[{:.4},{:.4},{:.4},{:.4}],"metallicFactor":{:.4},"roughnessFactor":{:.4}"#,
            m.base_color.r, m.base_color.g, m.base_color.b, m.base_color.a, m.metallic, m.roughness
        );
        if let Some(ti) = base_tex_idx {
            pbr_fields.push_str(&format!(r#","baseColorTexture":{{"index":{}}}"#, ti));
        }
        let mut extra_mat = String::new();
        if m.emissive.r > 1e-3 || m.emissive.g > 1e-3 || m.emissive.b > 1e-3 {
            extra_mat.push_str(&format!(
                r#","emissiveFactor":[{:.4},{:.4},{:.4}]"#,
                m.emissive.r.clamp(0.0, 1.0),
                m.emissive.g.clamp(0.0, 1.0),
                m.emissive.b.clamp(0.0, 1.0)
            ));
        }
        if m.base_color.a < 0.999 {
            extra_mat.push_str(r#","alphaMode":"BLEND""#);
        }
        materials_json.push(format!(
            r#"{{"name":"{}","pbrMetallicRoughness":{{{}}}{}}}"#,
            escape_json(&m.name),
            pbr_fields,
            extra_mat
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

        // 3. UV Coordinates TEXCOORD_0 (VEC2 f32, with TextureSettings transform applied)
        pad4(&mut bin);
        let uv_offset = bin.len();
        let ts = &obj.tex_settings;
        let rot_rad = ts.rotation_deg.to_radians();
        let (sin_r, cos_r) = rot_rad.sin_cos();
        for i in 0..local_m.vertices.len() {
            let raw_uv = local_m.uvs.get(i).copied().unwrap_or(crate::math::Vec2::ZERO);
            let du = (raw_uv.x - ts.pivot[0]) * ts.scale[0];
            let dv = (raw_uv.y - ts.pivot[1]) * ts.scale[1];
            let ru = du * cos_r - dv * sin_r + ts.pivot[0] + ts.offset[0] + ts.location[0];
            let rv = du * sin_r + dv * cos_r + ts.pivot[1] + ts.offset[1] + ts.location[1];
            bin.extend_from_slice(&ru.to_le_bytes());
            bin.extend_from_slice(&rv.to_le_bytes());
        }
        let uv_len = bin.len() - uv_offset;
        let bv_uv = buffer_views.len();
        buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}}"#, uv_offset, uv_len));
        let acc_uv = accessors.len();
        accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC2"}}"#, bv_uv, local_m.vertices.len()));

        // 4. Vertex Colors COLOR_0 (VEC4 f32)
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

        // 5. Optional Skinning Attributes (JOINTS_0 u16x4 + WEIGHTS_0 f32x4)
        let has_skin = !obj.skeleton.bones.is_empty();
        let mut skin_attr_str = String::new();
        let mut skin_idx_opt: Option<usize> = None;

        if has_skin {
            let num_bones = obj.skeleton.bones.len();
            pad4(&mut bin);
            let j_off = bin.len();
            for i in 0..local_m.vertices.len() {
                let sw = local_m.skin.get(i).copied().unwrap_or_default();
                for k in 0..4 {
                    let ji = (sw.joints[k] as usize).min(num_bones.saturating_sub(1)) as u16;
                    bin.extend_from_slice(&ji.to_le_bytes());
                }
            }
            let bv_j = buffer_views.len();
            buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}}"#, j_off, bin.len() - j_off));
            let acc_j = accessors.len();
            accessors.push(format!(r#"{{"bufferView":{},"componentType":5123,"count":{},"type":"VEC4"}}"#, bv_j, local_m.vertices.len()));

            pad4(&mut bin);
            let w_off = bin.len();
            for i in 0..local_m.vertices.len() {
                let sw = local_m.skin.get(i).copied().unwrap_or_default();
                let mut w = sw.weights;
                let sum: f32 = w.iter().copied().sum();
                if sum > 1e-6 {
                    for x in &mut w { *x /= sum; }
                } else {
                    w = [1.0, 0.0, 0.0, 0.0];
                }
                for x in w {
                    bin.extend_from_slice(&x.to_le_bytes());
                }
            }
            let bv_w = buffer_views.len();
            buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}}"#, w_off, bin.len() - w_off));
            let acc_w = accessors.len();
            accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC4"}}"#, bv_w, local_m.vertices.len()));

            skin_attr_str = format!(r#","JOINTS_0":{},"WEIGHTS_0":{}"#, acc_j, acc_w);
        }

        // 6. Triangle Indices (SCALAR u32)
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
            r#"{{"name":"{}","primitives":[{{"attributes":{{"POSITION":{},"NORMAL":{},"TEXCOORD_0":{},"COLOR_0":{}{}}},"indices":{},"material":{}}}]}}"#,
            escape_json(&obj.name), acc_pos, acc_norm, acc_uv, acc_col, skin_attr_str, acc_idx, mat_idx
        ));

        // 7. Build glTF Skin + Joint Nodes + Bone Clip Animations
        if has_skin {
            let bones = &obj.skeleton.bones;
            let first_joint_node = nodes.len();
            let mut joint_node_ids: Vec<usize> = Vec::with_capacity(bones.len());
            let mut obj_joint_roots: Vec<usize> = Vec::new();

            for (bi, bone) in bones.iter().enumerate() {
                let parent_head = bone
                    .parent
                    .and_then(|pi| bones.get(pi))
                    .map(|pb| pb.rest_head)
                    .unwrap_or(Vec3::ZERO);
                let rel_pos = bone.rest_head - parent_head;
                let rq = euler_deg_to_quat(bone.local_rotation_deg);
                let jn = nodes.len();
                nodes.push(GlbNode {
                    name: bone.name.clone(),
                    mesh: None,
                    skin: None,
                    translation: [rel_pos.x, rel_pos.y, rel_pos.z],
                    rotation: rq,
                    scale: [1.0, 1.0, 1.0],
                    children: Vec::new(),
                });
                joint_node_ids.push(jn);
                if bone.parent.is_none() {
                    obj_joint_roots.push(jn);
                }
                let _ = bi;
            }
            for (bi, bone) in bones.iter().enumerate() {
                if let Some(pi) = bone.parent {
                    if pi < bones.len() {
                        let p_node = first_joint_node + pi;
                        let c_node = first_joint_node + bi;
                        nodes[p_node].children.push(c_node);
                    }
                }
            }

            pad4(&mut bin);
            let ibm_off = bin.len();
            for bone in bones {
                let h = bone.rest_head;
                let mat16: [f32; 16] = [
                    1.0, 0.0, 0.0, 0.0,
                    0.0, 1.0, 0.0, 0.0,
                    0.0, 0.0, 1.0, 0.0,
                    -h.x, -h.y, -h.z, 1.0,
                ];
                for val in mat16 {
                    bin.extend_from_slice(&val.to_le_bytes());
                }
            }
            let bv_ibm = buffer_views.len();
            buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, ibm_off, bin.len() - ibm_off));
            let acc_ibm = accessors.len();
            accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"MAT4"}}"#, bv_ibm, bones.len()));

            let joints_csv: Vec<String> = joint_node_ids.iter().map(|i| i.to_string()).collect();
            let root_skel = obj_joint_roots.first().copied().unwrap_or(first_joint_node);
            let s_idx = skins_json.len();
            skins_json.push(format!(
                r#"{{"name":"{}_Skin","joints":[{}],"inverseBindMatrices":{},"skeleton":{}}}"#,
                escape_json(&obj.name),
                joints_csv.join(","),
                acc_ibm,
                root_skel
            ));
            skin_idx_opt = Some(s_idx);
            pending_joint_roots.push((obj_joint_roots, obj.parent_id));

            if let Some(clip) = &obj.clip {
                if !clip.keyframes.is_empty() {
                    let mut times: Vec<f32> = clip.keyframes.iter().map(|k| k.time_sec.max(0.0)).collect();
                    let mut kfs: Vec<&crate::rig::Keyframe> = clip.keyframes.iter().collect();
                    if kfs.len() == 1 {
                        times.push(clip.duration_sec.max(0.1));
                        kfs.push(kfs[0]);
                    }
                    let t_min = times.iter().copied().fold(f32::INFINITY, f32::min);
                    let t_max = times.iter().copied().fold(f32::NEG_INFINITY, f32::max);

                    pad4(&mut bin);
                    let bt_off = bin.len();
                    for &sec in &times {
                        bin.extend_from_slice(&sec.to_le_bytes());
                    }
                    let bv_bt = buffer_views.len();
                    buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, bt_off, bin.len() - bt_off));
                    let acc_bt = accessors.len();
                    accessors.push(format!(
                        r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"SCALAR","min":[{:.6}],"max":[{:.6}]}}"#,
                        bv_bt, times.len(), t_min, t_max
                    ));

                    let mut clip_channels = Vec::new();
                    let mut clip_samplers = Vec::new();
                    for (bi, bone) in bones.iter().enumerate() {
                        let any_rot = kfs.iter().any(|kf| kf.bone_rotations_deg.contains_key(&bi));
                        if !any_rot {
                            continue;
                        }
                        pad4(&mut bin);
                        let br_off = bin.len();
                        for kf in &kfs {
                            let rot = kf.bone_rotations_deg.get(&bi).copied().unwrap_or(bone.local_rotation_deg);
                            let qf = euler_deg_to_quat(rot);
                            for comp in qf {
                                bin.extend_from_slice(&comp.to_le_bytes());
                            }
                        }
                        let bv_br = buffer_views.len();
                        buffer_views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, br_off, bin.len() - br_off));
                        let acc_br = accessors.len();
                        accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC4"}}"#, bv_br, kfs.len()));

                        let s_i = clip_samplers.len();
                        clip_samplers.push(format!(r#"{{"input":{},"interpolation":"LINEAR","output":{}}}"#, acc_bt, acc_br));
                        clip_channels.push(format!(
                            r#"{{"sampler":{},"target":{{"node":{},"path":"rotation"}}}}"#,
                            s_i,
                            first_joint_node + bi
                        ));
                    }
                    if !clip_channels.is_empty() {
                        animations_json.push(format!(
                            r#"{{"name":"{}","channels":[{}],"samplers":[{}]}}"#,
                            escape_json(&clip.name),
                            clip_channels.join(","),
                            clip_samplers.join(",")
                        ));
                    }
                }
            }
        }

        let node_idx = nodes.len();
        nodes.push(GlbNode {
            name: obj.name.clone(),
            mesh: Some(mesh_idx),
            skin: skin_idx_opt,
            translation: [p.x, p.y, p.z],
            rotation: q,
            scale: [s.x, s.y, s.z],
            children: Vec::new(),
        });
        obj_id_to_node.insert(obj.id, node_idx);
        if let Some(pid) = obj.parent_id {
            pending_parents.push((node_idx, pid));
        } else {
            root_nodes.push(node_idx);
        }

        // 8. Object Keyframe Animation Channels (Translation, Rotation Quat, Scale)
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

            let s_tr = film_samplers.len();
            film_samplers.push(format!(r#"{{"input":{},"interpolation":"LINEAR","output":{}}}"#, acc_time, acc_tr));
            film_channels.push(format!(r#"{{"sampler":{},"target":{{"node":{},"path":"translation"}}}}"#, s_tr, node_idx));

            let s_rot = film_samplers.len();
            film_samplers.push(format!(r#"{{"input":{},"interpolation":"LINEAR","output":{}}}"#, acc_time, acc_rot));
            film_channels.push(format!(r#"{{"sampler":{},"target":{{"node":{},"path":"rotation"}}}}"#, s_rot, node_idx));

            let s_sc = film_samplers.len();
            film_samplers.push(format!(r#"{{"input":{},"interpolation":"LINEAR","output":{}}}"#, acc_time, acc_sc));
            film_channels.push(format!(r#"{{"sampler":{},"target":{{"node":{},"path":"scale"}}}}"#, s_sc, node_idx));
        }
    }

    for (child_node, pid) in pending_parents {
        if let Some(&parent_node) = obj_id_to_node.get(&pid) {
            if parent_node != child_node {
                nodes[parent_node].children.push(child_node);
            } else {
                root_nodes.push(child_node);
            }
        } else {
            root_nodes.push(child_node);
        }
    }
    for (jroots, pid_opt) in pending_joint_roots {
        for jr in jroots {
            if let Some(pid) = pid_opt {
                if let Some(&parent_node) = obj_id_to_node.get(&pid) {
                    nodes[parent_node].children.push(jr);
                    continue;
                }
            }
            root_nodes.push(jr);
        }
    }

    if !film_channels.is_empty() {
        animations_json.push(format!(
            r#"{{"name":"ForgeMesh_Film","channels":[{}],"samplers":[{}]}}"#,
            film_channels.join(","),
            film_samplers.join(",")
        ));
    }

    let nodes_json: Vec<String> = nodes
        .iter()
        .map(|n| {
            let mut parts = vec![format!(r#""name":"{}""#, escape_json(&n.name))];
            if let Some(mi) = n.mesh {
                parts.push(format!(r#""mesh":{}"#, mi));
            }
            if let Some(si) = n.skin {
                parts.push(format!(r#""skin":{}"#, si));
            }
            if !n.children.is_empty() {
                let cs: Vec<String> = n.children.iter().map(|c| c.to_string()).collect();
                parts.push(format!(r#""children":[{}]"#, cs.join(",")));
            }
            parts.push(format!(
                r#""translation":[{:.6},{:.6},{:.6}]"#,
                n.translation[0], n.translation[1], n.translation[2]
            ));
            parts.push(format!(
                r#""rotation":[{:.6},{:.6},{:.6},{:.6}]"#,
                n.rotation[0], n.rotation[1], n.rotation[2], n.rotation[3]
            ));
            parts.push(format!(
                r#""scale":[{:.6},{:.6},{:.6}]"#,
                n.scale[0], n.scale[1], n.scale[2]
            ));
            format!("{{{}}}", parts.join(","))
        })
        .collect();

    pad4(&mut bin);
    let root_csv: Vec<String> = root_nodes.iter().map(|i| i.to_string()).collect();
    let mut extras = String::new();
    if !images_json.is_empty() {
        extras.push_str(&format!(r#","images":[{}]"#, images_json.join(",")));
    }
    if !samplers_json.is_empty() {
        extras.push_str(&format!(r#","samplers":[{}]"#, samplers_json.join(",")));
    }
    if !textures_json.is_empty() {
        extras.push_str(&format!(r#","textures":[{}]"#, textures_json.join(",")));
    }
    if !skins_json.is_empty() {
        extras.push_str(&format!(r#","skins":[{}]"#, skins_json.join(",")));
    }
    if !animations_json.is_empty() {
        extras.push_str(&format!(r#","animations":[{}]"#, animations_json.join(",")));
    }

    let mut json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"ForgeMesh Studio Rust v6.2.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"materials":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]{}}}"#,
        root_csv.join(","),
        nodes_json.join(","),
        meshes_json.join(","),
        materials_json.join(","),
        accessors.join(","),
        buffer_views.join(","),
        bin.len(),
        extras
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

#[cfg(test)]
mod glb_universal_export_tests {
    use super::*;
    use crate::math::Color;
    use crate::primitives;
    use crate::rig::{AnimationClip, Keyframe};
    use std::collections::HashMap;

    #[test]
    fn test_glb_exports_uvs_png_texture_skin_bone_clip_and_groups() {
        let mut s = Scene::new();
        let gid = s.add_group("CharacterGroup");
        let oid = s.add_object("Hero", primitives::cube(1.6));
        let _ = s.set_parent(oid, Some(gid));

        if let Some(o) = s.objects.iter_mut().find(|x| x.id == oid) {
            o.has_custom_texture = true;
            o.texture.paint_uv_checker(4, Color::rgb(0.9, 0.2, 0.2), Color::rgb(0.2, 0.2, 0.9), 1.0);
            let b0 = o.skeleton.add_bone("Root", None, Vec3::new(0.0, -0.8, 0.0), Vec3::new(0.0, 0.0, 0.0));
            let b1 = o.skeleton.add_bone("Spine", Some(b0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.8, 0.0));
            o.skeleton.auto_weight_mesh(&mut o.mesh);
            let mut r0 = HashMap::new();
            r0.insert(b1, Vec3::ZERO);
            let mut r1 = HashMap::new();
            r1.insert(b1, Vec3::new(0.0, 0.0, 35.0));
            o.clip = Some(AnimationClip {
                name: "Wave".into(),
                duration_sec: 1.0,
                keyframes: vec![
                    Keyframe { time_sec: 0.0, bone_rotations_deg: r0 },
                    Keyframe { time_sec: 1.0, bone_rotations_deg: r1 },
                ],
            });
        }

        let glb = export_glb(&s);
        assert_eq!(&glb[0..4], b"glTF");
        let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let json_str = std::str::from_utf8(&glb[20..20 + json_len]).expect("valid utf8 gltf json");

        assert!(json_str.contains("\"TEXCOORD_0\""), "missing TEXCOORD_0");
        assert!(json_str.contains("\"COLOR_0\""), "missing COLOR_0");
        assert!(json_str.contains("\"JOINTS_0\""), "missing JOINTS_0");
        assert!(json_str.contains("\"WEIGHTS_0\""), "missing WEIGHTS_0");
        assert!(json_str.contains("\"baseColorTexture\""), "missing baseColorTexture");
        assert!(json_str.contains("\"mimeType\":\"image/png\""), "missing embedded PNG");
        assert!(json_str.contains("\"skins\":"), "missing skins");
        assert!(json_str.contains("\"inverseBindMatrices\""), "missing inverseBindMatrices");
        assert!(json_str.contains("\"name\":\"Wave\""), "missing skeletal Wave clip");
        assert!(json_str.contains("\"name\":\"CharacterGroup\""), "missing group node");
        assert!(json_str.contains("\"children\":["), "missing parent-child hierarchy");

        let imported = crate::io_import::import_model("hero.glb", &glb, false).expect("GLB roundtrip import");
        assert!(!imported.parts.is_empty());
    }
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
