//! Native ForgeMesh Studio Project (.fmproj) Full-Scene Serialization & Deserialization.
//! Preserves every individual object (never merges into one OBJ), colors, PBR materials,
//! custom image/UV textures, vertex colors, Camera & Light objects, parent-child hierarchy,
//! animation keyframes, timeline, and studio lighting settings.

use crate::anim::Easing;
use crate::io_import::{decode_base64, encode_base64, parse_json_str, JsonVal};
use crate::material::{ProceduralShader, TextureCanvas};
use crate::math::{Color, Vec2, Vec3};
use crate::mesh::Mesh;
use crate::scene::{LightKind, ObjectKind, Scene, SceneObject, Transform};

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

fn easing_to_str(e: Easing) -> &'static str {
    match e {
        Easing::Linear => "linear",
        Easing::Bezier => "ease",
        Easing::Step => "step",
        Easing::Bounce => "bounce",
    }
}

fn str_to_easing(s: &str) -> Easing {
    match s {
        "linear" => Easing::Linear,
        "step" => Easing::Step,
        "bounce" => Easing::Bounce,
        _ => Easing::Bezier,
    }
}

fn str_to_shader(s: &str) -> ProceduralShader {
    match s.to_ascii_lowercase().as_str() {
        "checker" => ProceduralShader::Checker,
        "brick" => ProceduralShader::Brick,
        "marble" => ProceduralShader::Marble,
        "wood" => ProceduralShader::Wood,
        "carbon" => ProceduralShader::Carbon,
        _ => ProceduralShader::Solid,
    }
}

fn str_to_kind(s: &str) -> ObjectKind {
    match s {
        "camera" => ObjectKind::Camera,
        "group" => ObjectKind::Group,
        "light_sun" => ObjectKind::Light(LightKind::Sun),
        "light_point" => ObjectKind::Light(LightKind::Point),
        "light_spot" => ObjectKind::Light(LightKind::Spot),
        "light_area" => ObjectKind::Light(LightKind::Area),
        _ => ObjectKind::Mesh,
    }
}

/// Serializes the entire `Scene` into a self-contained `.fmproj` JSON string.
pub fn save_project_json(scene: &Scene) -> String {
    let mut out = String::with_capacity(8192);
    out.push_str("{\"format\":\"forgemesh_project\",\"version\":1,");
    out.push_str(&format!("\"next_id\":{},", scene.next_id));
    match scene.selected_id {
        Some(id) => out.push_str(&format!("\"selected_id\":{},", id)),
        None => out.push_str("\"selected_id\":null,"),
    }
    match scene.active_camera_id {
        Some(id) => out.push_str(&format!("\"active_camera_id\":{},", id)),
        None => out.push_str("\"active_camera_id\":null,"),
    }
    let tl = &scene.timeline;
    out.push_str(&format!(
        "\"timeline\":{{\"start\":{},\"end\":{},\"fps\":{:.2},\"current\":{:.2}}},",
        tl.start_frame, tl.end_frame, tl.fps, tl.current_frame
    ));
    let l = &scene.lighting;
    out.push_str(&format!(
        "\"lighting\":{{\"env_preset\":{},\"exposure\":{:.4},\"ibl\":{:.4},\"ao\":{:.4},\"sun_az\":{:.2}}},",
        l.env_preset, l.exposure, l.ibl_strength, l.ao_strength, l.sun_azimuth_deg
    ));

    out.push_str("\"objects\":[");
    for (oi, obj) in scene.objects.iter().enumerate() {
        if oi > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_str(&format!("\"id\":{},", obj.id));
        out.push_str(&format!("\"name\":\"{}\",", escape_json(&obj.name)));
        out.push_str(&format!("\"kind\":\"{}\",", obj.kind.as_str()));
        match obj.parent_id {
            Some(pid) => out.push_str(&format!("\"parent_id\":{},", pid)),
            None => out.push_str("\"parent_id\":null,"),
        }
        out.push_str(&format!("\"visible\":{},", obj.visible));
        out.push_str(&format!("\"smooth\":{},", obj.smooth_shaded));
        out.push_str(&format!("\"fov\":{:.3},", obj.camera_fov_deg));
        out.push_str(&format!("\"intensity\":{:.3},", obj.light_intensity));

        let p = obj.transform.position;
        let r = obj.transform.rotation_deg;
        let s = obj.transform.scale;
        out.push_str(&format!(
            "\"pos\":[{:.5},{:.5},{:.5}],\"rot\":[{:.4},{:.4},{:.4}],\"scale\":[{:.5},{:.5},{:.5}],",
            p.x, p.y, p.z, r.x, r.y, r.z, s.x, s.y, s.z
        ));

        let m = &obj.material;
        out.push_str(&format!(
            "\"mat\":{{\"name\":\"{}\",\"color\":[{:.4},{:.4},{:.4}],\"metallic\":{:.4},\"roughness\":{:.4},\"emissive\":[{:.4},{:.4},{:.4}],\"shader\":\"{}\",\"shader_scale\":{:.3}}},",
            escape_json(&m.name),
            m.base_color.r, m.base_color.g, m.base_color.b,
            m.metallic, m.roughness,
            m.emissive.r, m.emissive.g, m.emissive.b,
            m.shader.as_str(), m.shader_scale
        ));

        // Mesh data (only for Mesh objects)
        if obj.kind == ObjectKind::Mesh && !obj.mesh.vertices.is_empty() {
            out.push_str("\"verts\":[");
            for (i, v) in obj.mesh.vertices.iter().enumerate() {
                if i > 0 { out.push(','); }
                out.push_str(&format!("{:.5},{:.5},{:.5}", v.x, v.y, v.z));
            }
            out.push_str("],\"faces\":[");
            for (i, f) in obj.mesh.faces.iter().enumerate() {
                if i > 0 { out.push(','); }
                out.push('[');
                for (j, &vi) in f.iter().enumerate() {
                    if j > 0 { out.push(','); }
                    out.push_str(&vi.to_string());
                }
                out.push(']');
            }
            out.push_str("],");
            if obj.mesh.uvs.len() == obj.mesh.vertices.len() {
                out.push_str("\"uvs\":[");
                for (i, uv) in obj.mesh.uvs.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    out.push_str(&format!("{:.4},{:.4}", uv.x, uv.y));
                }
                out.push_str("],");
            }
            // Save vertex colors only if non-white
            let has_vcol = obj.mesh.colors.iter().any(|c| {
                (c.r - 1.0).abs() > 0.005 || (c.g - 1.0).abs() > 0.005 || (c.b - 1.0).abs() > 0.005
            });
            if has_vcol && obj.mesh.colors.len() == obj.mesh.vertices.len() {
                out.push_str("\"vcols\":[");
                for (i, c) in obj.mesh.colors.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    out.push_str(&format!("{:.3},{:.3},{:.3}", c.r, c.g, c.b));
                }
                out.push_str("],");
            }
        }

        // Custom texture canvas (base64 RGB)
        if obj.has_custom_texture {
            let rgb = obj.texture.to_rgb_bytes();
            let b64 = encode_base64(&rgb);
            out.push_str(&format!(
                "\"texture\":{{\"w\":{},\"h\":{},\"rgb_b64\":\"{}\"}},",
                obj.texture.width, obj.texture.height, b64
            ));
        }

        // Rigid Body Physics
        if obj.physics.body_type != crate::physics::RigidBodyType::None {
            out.push_str(&format!(
                "\"phys\":{{\"t\":\"{}\",\"sh\":\"{}\",\"m\":{:.3},\"b\":{:.3},\"f\":{:.3},\"iv\":[{:.3},{:.3},{:.3}]}},",
                obj.physics.body_type.as_str(),
                obj.physics.shape.as_str(),
                obj.physics.mass,
                obj.physics.bounciness,
                obj.physics.friction,
                obj.physics.initial_velocity.x,
                obj.physics.initial_velocity.y,
                obj.physics.initial_velocity.z,
            ));
        }

        // Animation keyframes
        out.push_str("\"keys\":[");
        for (ki, kf) in obj.anim_track.keyframes.iter().enumerate() {
            if ki > 0 { out.push(','); }
            out.push_str(&format!(
                "{{\"f\":{},\"p\":[{:.4},{:.4},{:.4}],\"r\":[{:.3},{:.3},{:.3}],\"s\":[{:.4},{:.4},{:.4}],\"e\":\"{}\",\"c\":[{:.3},{:.3},{:.3},{:.3}]}}",
                kf.frame,
                kf.position.x, kf.position.y, kf.position.z,
                kf.rotation_deg.x, kf.rotation_deg.y, kf.rotation_deg.z,
                kf.scale.x, kf.scale.y, kf.scale.z,
                easing_to_str(kf.easing),
                kf.curve[0], kf.curve[1], kf.curve[2], kf.curve[3]
            ));
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    out
}

fn j_vec3(v: Option<&JsonVal>, default: Vec3) -> Vec3 {
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        if arr.len() >= 3 {
            let x = arr[0].as_f64().unwrap_or(default.x as f64) as f32;
            let y = arr[1].as_f64().unwrap_or(default.y as f64) as f32;
            let z = arr[2].as_f64().unwrap_or(default.z as f64) as f32;
            return Vec3::new(x, y, z);
        }
    }
    default
}

fn j_bool(v: Option<&JsonVal>, default: bool) -> bool {
    match v {
        Some(JsonVal::Bool(b)) => *b,
        _ => default,
    }
}

/// Deserializes a `.fmproj` JSON string back into a complete `Scene`.
pub fn load_project_json(raw: &str) -> Result<Scene, String> {
    let root = parse_json_str(raw)?;
    let objs_arr = root
        .get("objects")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Invalid .fmproj: missing 'objects' array".to_string())?;

    let mut scene = Scene::new();
    let mut max_id = 0u64;

    if let Some(tl) = root.get("timeline") {
        if let Some(s) = tl.get("start").and_then(|v| v.as_f64()) {
            scene.timeline.start_frame = s as i32;
        }
        if let Some(e) = tl.get("end").and_then(|v| v.as_f64()) {
            scene.timeline.end_frame = (e as i32).max(2);
        }
        if let Some(fps) = tl.get("fps").and_then(|v| v.as_f64()) {
            scene.timeline.fps = (fps as f32).clamp(1.0, 120.0);
        }
        if let Some(cur) = tl.get("current").and_then(|v| v.as_f64()) {
            scene.timeline.current_frame = cur as f32;
        }
    }

    if let Some(li) = root.get("lighting") {
        if let Some(ep) = li.get("env_preset").and_then(|v| v.as_f64()) {
            scene.lighting.env_preset = (ep as u32) % 4;
        }
        if let Some(ex) = li.get("exposure").and_then(|v| v.as_f64()) {
            scene.lighting.exposure = (ex as f32).clamp(0.3, 2.8);
        }
        if let Some(ib) = li.get("ibl").and_then(|v| v.as_f64()) {
            scene.lighting.ibl_strength = (ib as f32).clamp(0.0, 2.5);
        }
        if let Some(ao) = li.get("ao").and_then(|v| v.as_f64()) {
            scene.lighting.ao_strength = (ao as f32).clamp(0.0, 1.5);
        }
        if let Some(az) = li.get("sun_az").and_then(|v| v.as_f64()) {
            scene.lighting.sun_azimuth_deg = az as f32;
        }
    }

    for item in objs_arr {
        let id = item.get("id").and_then(|v| v.as_f64()).unwrap_or((max_id + 1) as f64) as u64;
        max_id = max_id.max(id);
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("Object").to_string();
        let kind = str_to_kind(item.get("kind").and_then(|v| v.as_str()).unwrap_or("mesh"));

        let mesh = if kind == ObjectKind::Mesh {
            let mut verts = Vec::new();
            if let Some(va) = item.get("verts").and_then(|v| v.as_array()) {
                for ch in va.chunks_exact(3) {
                    verts.push(Vec3::new(
                        ch[0].as_f64().unwrap_or(0.0) as f32,
                        ch[1].as_f64().unwrap_or(0.0) as f32,
                        ch[2].as_f64().unwrap_or(0.0) as f32,
                    ));
                }
            }
            let mut faces = Vec::new();
            if let Some(fa) = item.get("faces").and_then(|v| v.as_array()) {
                for f in fa {
                    if let Some(idxs) = f.as_array() {
                        let face: Vec<usize> = idxs
                            .iter()
                            .filter_map(|x| x.as_f64().map(|n| n as usize))
                            .filter(|&vi| vi < verts.len())
                            .collect();
                        if face.len() >= 3 {
                            faces.push(face);
                        }
                    }
                }
            }
            let mut m = Mesh::new(verts, faces);
            if let Some(ua) = item.get("uvs").and_then(|v| v.as_array()) {
                let uvs: Vec<Vec2> = ua
                    .chunks_exact(2)
                    .map(|ch| Vec2::new(ch[0].as_f64().unwrap_or(0.0) as f32, ch[1].as_f64().unwrap_or(0.0) as f32))
                    .collect();
                if uvs.len() == m.vertices.len() {
                    m.uvs = uvs;
                }
            }
            if let Some(ca) = item.get("vcols").and_then(|v| v.as_array()) {
                let cols: Vec<Color> = ca
                    .chunks_exact(3)
                    .map(|ch| Color::rgb(
                        ch[0].as_f64().unwrap_or(1.0) as f32,
                        ch[1].as_f64().unwrap_or(1.0) as f32,
                        ch[2].as_f64().unwrap_or(1.0) as f32,
                    ))
                    .collect();
                if cols.len() == m.vertices.len() {
                    m.colors = cols;
                }
            }
            m
        } else {
            Mesh::empty()
        };

        let mut obj = SceneObject::new(id, name, mesh);
        obj.kind = kind;
        obj.parent_id = item.get("parent_id").and_then(|v| v.as_f64()).map(|n| n as u64);
        obj.visible = j_bool(item.get("visible"), true);
        obj.smooth_shaded = j_bool(item.get("smooth"), false);
        obj.camera_fov_deg = item.get("fov").and_then(|v| v.as_f64()).unwrap_or(45.0) as f32;
        obj.light_intensity = item.get("intensity").and_then(|v| v.as_f64()).unwrap_or(2.5) as f32;

        obj.transform = Transform {
            position: j_vec3(item.get("pos"), Vec3::ZERO),
            rotation_deg: j_vec3(item.get("rot"), Vec3::ZERO),
            scale: j_vec3(item.get("scale"), Vec3::ONE),
        };

        if let Some(mat) = item.get("mat") {
            if let Some(mn) = mat.get("name").and_then(|v| v.as_str()) {
                obj.material.name = mn.to_string();
            }
            let c = j_vec3(mat.get("color"), Vec3::new(0.76, 0.80, 0.85));
            obj.material.base_color = Color::rgb(c.x.clamp(0.0, 1.0), c.y.clamp(0.0, 1.0), c.z.clamp(0.0, 1.0));
            obj.material.metallic = mat.get("metallic").and_then(|v| v.as_f64()).unwrap_or(0.1) as f32;
            obj.material.roughness = mat.get("roughness").and_then(|v| v.as_f64()).unwrap_or(0.45) as f32;
            let em = j_vec3(mat.get("emissive"), Vec3::ZERO);
            obj.material.emissive = Color::rgb(em.x.clamp(0.0, 4.0), em.y.clamp(0.0, 4.0), em.z.clamp(0.0, 4.0));
            if let Some(sh) = mat.get("shader").and_then(|v| v.as_str()) {
                obj.material.shader = str_to_shader(sh);
            }
            if let Some(sc) = mat.get("shader_scale").and_then(|v| v.as_f64()) {
                obj.material.shader_scale = (sc as f32).clamp(0.5, 24.0);
            }
        }

        if let Some(tex) = item.get("texture") {
            let tw = tex.get("w").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            let th = tex.get("h").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            if let Some(b64) = tex.get("rgb_b64").and_then(|v| v.as_str()) {
                let rgb = decode_base64(b64);
                if tw > 0 && th > 0 && rgb.len() >= tw * th * 3 {
                    obj.texture = TextureCanvas::from_rgb_bytes(tw, th, &rgb);
                    obj.has_custom_texture = true;
                }
            }
        }

        if let Some(ph) = item.get("phys") {
            obj.physics.body_type = crate::physics::RigidBodyType::from_str_loose(
                ph.get("t").and_then(|v| v.as_str()).unwrap_or("None")
            );
            obj.physics.shape = crate::physics::ColliderShape::from_str_loose(
                ph.get("sh").and_then(|v| v.as_str()).unwrap_or("Auto")
            );
            obj.physics.mass = ph.get("m").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            obj.physics.bounciness = ph.get("b").and_then(|v| v.as_f64()).unwrap_or(0.35) as f32;
            obj.physics.friction = ph.get("f").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
            obj.physics.initial_velocity = j_vec3(ph.get("iv"), Vec3::ZERO);
            obj.physics.velocity = obj.physics.initial_velocity;
        }

        if let Some(ka) = item.get("keys").and_then(|v| v.as_array()) {
            for k in ka {
                let frame = k.get("f").and_then(|v| v.as_f64()).unwrap_or(1.0) as i32;
                let pos = j_vec3(k.get("p"), Vec3::ZERO);
                let rot = j_vec3(k.get("r"), Vec3::ZERO);
                let scl = j_vec3(k.get("s"), Vec3::ONE);
                let easing = str_to_easing(k.get("e").and_then(|v| v.as_str()).unwrap_or("ease"));
                obj.anim_track.insert_or_update(
                    frame,
                    &Transform { position: pos, rotation_deg: rot, scale: scl },
                    easing,
                );
                if let Some(ca) = k.get("c").and_then(|v| v.as_array()) {
                    if ca.len() >= 4 {
                        let curve = [
                            ca[0].as_f64().unwrap_or(0.42) as f32,
                            ca[1].as_f64().unwrap_or(0.0) as f32,
                            ca[2].as_f64().unwrap_or(0.58) as f32,
                            ca[3].as_f64().unwrap_or(1.0) as f32,
                        ];
                        obj.anim_track.set_keyframe_curve(frame, easing, curve);
                    }
                }
            }
            obj.anim_track.keyframes.sort_by_key(|k| k.frame);
        }

        scene.objects.push(obj);
    }

    let saved_next = root.get("next_id").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    scene.next_id = saved_next.max(max_id + 1);
    scene.active_camera_id = root.get("active_camera_id").and_then(|v| v.as_f64()).map(|n| n as u64);
    if let Some(sid) = root.get("selected_id").and_then(|v| v.as_f64()).map(|n| n as u64) {
        if scene.objects.iter().any(|o| o.id == sid) {
            scene.select_single(sid);
        }
    } else if let Some(first) = scene.objects.first() {
        let fid = first.id;
        scene.select_single(fid);
    }
    scene.sync_lights_from_objects();
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives;

    #[test]
    fn test_fmproj_full_scene_roundtrip_preserves_objects_colors_and_textures() {
        let mut s = Scene::new();
        let id1 = s.add_object("RedCube", primitives::cube(1.5));
        if let Some(o) = s.objects.iter_mut().find(|o| o.id == id1) {
            o.material.base_color = Color::rgb(0.92, 0.18, 0.24);
            o.material.metallic = 0.75;
            o.material.roughness = 0.22;
            o.texture = TextureCanvas::new(16, 16, Color::rgb(0.2, 0.8, 0.4));
            o.has_custom_texture = true;
            o.transform.position = Vec3::new(1.5, 2.0, -0.5);
        }
        let id2 = s.add_object("BlueSphere", primitives::uv_sphere(0.8, 12, 8));
        if let Some(o) = s.objects.iter_mut().find(|o| o.id == id2) {
            o.material.base_color = Color::rgb(0.15, 0.45, 0.95);
            o.parent_id = Some(id1);
        }
        let cam_id = s.add_camera("HeroCam", Vec3::new(0.0, 2.0, 6.0), Some(Vec3::ZERO), 40.0);
        let li_id = s.add_light_object("WarmSun", LightKind::Sun, Vec3::new(3.0, 5.0, 2.0), Color::rgb(1.0, 0.9, 0.7), 3.0);

        let json = save_project_json(&s);
        let loaded = load_project_json(&json).expect("load_project_json failed");

        assert_eq!(loaded.objects.len(), 4, "All 4 objects must stay separate");
        assert_eq!(loaded.active_camera_id, Some(cam_id));
        let o1 = loaded.objects.iter().find(|o| o.id == id1).unwrap();
        assert_eq!(o1.name, "RedCube");
        assert!((o1.material.base_color.r - 0.92).abs() < 0.01);
        assert!((o1.material.metallic - 0.75).abs() < 0.01);
        assert!(o1.has_custom_texture);
        assert_eq!(o1.texture.width, 16);
        let o2 = loaded.objects.iter().find(|o| o.id == id2).unwrap();
        assert_eq!(o2.parent_id, Some(id1));
        assert!((o2.material.base_color.b - 0.95).abs() < 0.01);
        let li = loaded.objects.iter().find(|o| o.id == li_id).unwrap();
        assert_eq!(li.kind, ObjectKind::Light(LightKind::Sun));
    }
}
