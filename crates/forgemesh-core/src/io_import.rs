//! Universal Zero-Dependency Pure-Rust 3D Model Importer.
//!
//! Supported formats (auto-detected by magic bytes and/or filename extension):
//! - `.obj`  — Wavefront OBJ (positions, UVs, quads & n-gons, negative indices)
//! - `.glb`  — Binary glTF 2.0 (multi-mesh, node TRS/matrix hierarchy, UVs, vertex colors, PBR base color)
//! - `.gltf` — JSON glTF 2.0 (embedded base64 data URI buffers, full node hierarchy)
//! - `.fbx`  — Autodesk FBX 7.x ASCII & Binary (including RFC-1950 zlib-compressed binary arrays!)
//! - `.stl`  — Binary & ASCII STL (with spatial vertex welding)
//! - `.ply`  — Stanford PLY (ASCII, binary little-endian, binary big-endian, UVs & vertex colors)
//! - `.dae`  — COLLADA XML (`<triangles>`, `<polylist>`, `<polygons>`)
//! - `.off`  — Geomview Object File Format (OFF / NOFF / COFF)
//! - `.usda` — Pixar / Blender USD ASCII (`points`, `faceVertexCounts`, `faceVertexIndices`)

use crate::math::{Color, Mat4, Vec2, Vec3};
use crate::mesh::Mesh;
use std::collections::HashMap;

/// A single imported mesh part with optional name and PBR base color.
#[derive(Debug, Clone)]
pub struct ImportedPart {
    pub name: String,
    pub mesh: Mesh,
    pub base_color: Option<Color>,
}

/// Result of importing a 3D model file.
#[derive(Debug, Clone)]
pub struct ImportedModel {
    pub format: String,
    pub parts: Vec<ImportedPart>,
}

impl ImportedModel {
    pub fn total_vertices(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.vertices.len()).sum()
    }

    pub fn total_triangles(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangulate().len()).sum()
    }

    /// Combines all parts into a single `Mesh` if needed.
    pub fn into_merged_mesh(self) -> Mesh {
        if self.parts.len() == 1 {
            return self.parts.into_iter().next().unwrap().mesh;
        }
        let mut verts = Vec::new();
        let mut faces = Vec::new();
        let mut uvs = Vec::new();
        let mut colors = Vec::new();
        for mut part in self.parts {
            part.mesh.ensure_attributes();
            let base = verts.len();
            verts.extend_from_slice(&part.mesh.vertices);
            uvs.extend_from_slice(&part.mesh.uvs);
            colors.extend_from_slice(&part.mesh.colors);
            for f in part.mesh.faces {
                faces.push(f.into_iter().map(|i| i + base).collect());
            }
        }
        let mut m = Mesh::new(verts, faces);
        if uvs.len() == m.vertices.len() {
            m.uvs = uvs;
        }
        if colors.len() == m.vertices.len() {
            m.colors = colors;
        }
        m
    }
}

/// Supported file extensions (lowercase, without dot).
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "obj", "glb", "gltf", "fbx", "stl", "ply", "dae", "off", "usda", "usd",
];

/// Universal 3D model importer entry point.
///
/// Auto-detects format from magic bytes first, then filename extension, then text heuristics.
/// If `auto_fit` is true, normalizes the imported model so its largest dimension fits cleanly
/// inside a 2.4-unit viewport cube resting on `y = 0`.
pub fn import_model(filename: &str, bytes: &[u8], auto_fit: bool) -> Result<ImportedModel, String> {
    if bytes.is_empty() {
        return Err("Empty 3D model file".to_string());
    }

    let stem = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(filename)
        .split('.')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported");

    let ext = filename
        .rsplit('.')
        .next()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let mut model = detect_and_parse(stem, &ext, bytes)?;

    // Filter out any empty parts and ensure valid mesh attributes
    model.parts.retain(|p| !p.mesh.vertices.is_empty() && !p.mesh.faces.is_empty());
    if model.parts.is_empty() {
        return Err(format!("{} file contained no valid geometry", model.format));
    }
    for p in &mut model.parts {
        p.mesh.ensure_attributes();
    }

    if auto_fit {
        normalize_model_bounds(&mut model, 2.4);
    }

    Ok(model)
}

fn detect_and_parse(stem: &str, ext: &str, bytes: &[u8]) -> Result<ImportedModel, String> {
    // 1. Magic-byte detection (highest confidence)
    if bytes.len() >= 12 && &bytes[0..4] == b"glTF" {
        return import_glb(stem, bytes);
    }
    if bytes.len() >= 23 && bytes.starts_with(b"Kaydara FBX Binary  \0") {
        return import_fbx_binary(stem, bytes);
    }
    if bytes.starts_with(b"ply\n") || bytes.starts_with(b"ply\r\n") {
        return import_ply(stem, bytes);
    }
    if bytes.starts_with(b"#usda ") {
        return import_usda(stem, &String::from_utf8_lossy(bytes));
    }

    // 2. Extension-guided dispatch
    match ext {
        "glb" => import_glb(stem, bytes),
        "gltf" => import_gltf_json(stem, &String::from_utf8_lossy(bytes), None),
        "obj" => import_obj_rich(stem, &String::from_utf8_lossy(bytes)),
        "fbx" => import_fbx_ascii(stem, &String::from_utf8_lossy(bytes)),
        "stl" => import_stl(stem, bytes),
        "ply" => import_ply(stem, bytes),
        "dae" => import_dae(stem, &String::from_utf8_lossy(bytes)),
        "off" => import_off(stem, &String::from_utf8_lossy(bytes)),
        "usda" | "usd" => import_usda(stem, &String::from_utf8_lossy(bytes)),
        _ => {
            // 3. Content heuristics when extension is missing or generic (.bin / content URI)
            let head = &bytes[..bytes.len().min(512)];
            let head_str = String::from_utf8_lossy(head);
            let trimmed = head_str.trim_start();
            if trimmed.starts_with('{') && trimmed.contains("\"asset\"") {
                return import_gltf_json(stem, &String::from_utf8_lossy(bytes), None);
            }
            if trimmed.starts_with("<?xml") || trimmed.contains("<COLLADA") {
                return import_dae(stem, &String::from_utf8_lossy(bytes));
            }
            if trimmed.starts_with("OFF") || trimmed.starts_with("COFF") || trimmed.starts_with("NOFF") {
                return import_off(stem, &String::from_utf8_lossy(bytes));
            }
            if trimmed.contains("FBXHeaderExtension") || trimmed.contains("; FBX ") {
                return import_fbx_ascii(stem, &String::from_utf8_lossy(bytes));
            }
            if trimmed.starts_with("solid ") && String::from_utf8_lossy(bytes).contains("facet normal") {
                return import_stl_ascii(stem, &String::from_utf8_lossy(bytes));
            }
            if is_valid_binary_stl(bytes) {
                return import_stl_binary(stem, bytes);
            }
            if head_str.contains("\nv ") || trimmed.starts_with("v ") || trimmed.starts_with("# ") || trimmed.starts_with("o ") {
                return import_obj_rich(stem, &String::from_utf8_lossy(bytes));
            }
            Err(format!(
                "Unsupported 3D format '{}'. Supported: .obj, .glb, .gltf, .fbx, .stl, .ply, .dae, .off, .usda",
                if ext.is_empty() { "unknown" } else { ext }
            ))
        }
    }
}

/// Scales and centers the entire imported model uniformly so its largest extent is `target_size`
/// resting cleanly on y = 0.
fn normalize_model_bounds(model: &mut ImportedModel, target_size: f32) {
    let mut min_v = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
    let mut max_v = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for part in &model.parts {
        for &v in &part.mesh.vertices {
            if !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite() {
                continue;
            }
            min_v.x = min_v.x.min(v.x);
            min_v.y = min_v.y.min(v.y);
            min_v.z = min_v.z.min(v.z);
            max_v.x = max_v.x.max(v.x);
            max_v.y = max_v.y.max(v.y);
            max_v.z = max_v.z.max(v.z);
        }
    }
    if !min_v.x.is_finite() || !max_v.x.is_finite() {
        return;
    }
    let ext = max_v - min_v;
    let max_dim = ext.x.max(ext.y).max(ext.z);
    if max_dim < 1e-6 {
        return;
    }
    let scale = target_size / max_dim;
    let cx = (min_v.x + max_v.x) * 0.5;
    let cz = (min_v.z + max_v.z) * 0.5;
    let min_y = min_v.y;

    for part in &mut model.parts {
        for v in &mut part.mesh.vertices {
            v.x = (v.x - cx) * scale;
            v.y = (v.y - min_y) * scale;
            v.z = (v.z - cz) * scale;
        }
    }
}

// ============================================================================
// 1. WAVEFRONT OBJ (Rich: positions, UVs, multi-object/group, quads & n-gons)
// ============================================================================

fn import_obj_rich(stem: &str, src: &str) -> Result<ImportedModel, String> {
    let mut positions: Vec<Vec3> = Vec::new();
    let mut texcoords: Vec<Vec2> = Vec::new();
    let mut uv_map: Vec<Option<Vec2>> = Vec::new();
    let mut groups: Vec<(String, Vec<Vec<usize>>)> = Vec::new();
    let mut cur_name = stem.to_string();
    let mut cur_faces: Vec<Vec<usize>> = Vec::new();

    for line in src.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(rest) = l.strip_prefix("o ") {
            let n = rest.trim();
            if !n.is_empty() {
                if !cur_faces.is_empty() {
                    groups.push((cur_name.clone(), std::mem::take(&mut cur_faces)));
                }
                cur_name = n.to_string();
            }
        } else if let Some(rest) = l.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|t| t.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
                uv_map.push(None);
            }
        } else if let Some(rest) = l.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|t| t.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                texcoords.push(Vec2::new(u, v));
            }
        } else if let Some(rest) = l.strip_prefix("f ") {
            let mut face = Vec::new();
            for tok in rest.split_whitespace() {
                let mut parts = tok.split('/');
                let v_str = parts.next().unwrap_or("");
                let vt_str = parts.next().unwrap_or("");
                if let Ok(idx) = v_str.parse::<isize>() {
                    let vi = if idx > 0 {
                        (idx - 1) as usize
                    } else {
                        (positions.len() as isize + idx) as usize
                    };
                    if vi < positions.len() {
                        face.push(vi);
                        if !vt_str.is_empty() {
                            if let Ok(tidx) = vt_str.parse::<isize>() {
                                let ti = if tidx > 0 {
                                    (tidx - 1) as usize
                                } else {
                                    (texcoords.len() as isize + tidx) as usize
                                };
                                if ti < texcoords.len() && uv_map[vi].is_none() {
                                    uv_map[vi] = Some(texcoords[ti]);
                                }
                            }
                        }
                    }
                }
            }
            if face.len() >= 3 {
                cur_faces.push(face);
            }
        }
    }
    if !cur_faces.is_empty() {
        groups.push((cur_name, cur_faces));
    }

    if positions.is_empty() || groups.is_empty() {
        return Err("OBJ contained no valid vertices or faces".to_string());
    }

    let mut parts = Vec::with_capacity(groups.len());
    for (gname, gfaces) in groups {
        let mut remap: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        let mut local_verts: Vec<Vec3> = Vec::new();
        let mut local_uvs: Vec<Option<Vec2>> = Vec::new();
        let mut local_faces: Vec<Vec<usize>> = Vec::with_capacity(gfaces.len());
        for f in gfaces {
            let mut lf = Vec::with_capacity(f.len());
            for vi in f {
                let nvi = *remap.entry(vi).or_insert_with(|| {
                    let idx = local_verts.len();
                    local_verts.push(positions[vi]);
                    local_uvs.push(uv_map[vi]);
                    idx
                });
                lf.push(nvi);
            }
            local_faces.push(lf);
        }
        let has_uvs = local_uvs.iter().any(|u| u.is_some());
        let mut mesh = Mesh::new(local_verts, local_faces);
        if has_uvs {
            for (i, u) in local_uvs.into_iter().enumerate() {
                if let Some(uv) = u {
                    if i < mesh.uvs.len() {
                        mesh.uvs[i] = uv;
                    }
                }
            }
        }
        parts.push(ImportedPart {
            name: gname,
            mesh,
            base_color: None,
        });
    }

    Ok(ImportedModel {
        format: "OBJ".to_string(),
        parts,
    })
}

// ============================================================================
// 2. STL (Binary & ASCII with Spatial Vertex Welding)
// ============================================================================

fn is_valid_binary_stl(bytes: &[u8]) -> bool {
    if bytes.len() < 84 {
        return false;
    }
    let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let expected = 84usize.saturating_add(tri_count.saturating_mul(50));
    tri_count > 0 && expected <= bytes.len() && (bytes.len() - expected) < 512
}

fn import_stl(stem: &str, bytes: &[u8]) -> Result<ImportedModel, String> {
    if !is_valid_binary_stl(bytes) {
        let text = String::from_utf8_lossy(bytes);
        if text.trim_start().starts_with("solid") && text.contains("facet") {
            return import_stl_ascii(stem, &text);
        }
    }
    if is_valid_binary_stl(bytes) {
        return import_stl_binary(stem, bytes);
    }
    let text = String::from_utf8_lossy(bytes);
    if text.contains("vertex") {
        return import_stl_ascii(stem, &text);
    }
    Err("Invalid STL file (neither valid Binary nor ASCII STL)".to_string())
}

fn weld_triangles(tris: &[(Vec3, Vec3, Vec3)]) -> Mesh {
    let mut verts: Vec<Vec3> = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::with_capacity(tris.len());
    let mut map: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let quant = 10000.0f32;

    let mut add_v = |p: Vec3| -> usize {
        let key = (
            (p.x * quant).round() as i64,
            (p.y * quant).round() as i64,
            (p.z * quant).round() as i64,
        );
        if let Some(&idx) = map.get(&key) {
            idx
        } else {
            let idx = verts.len();
            verts.push(p);
            map.insert(key, idx);
            idx
        }
    };

    for &(a, b, c) in tris {
        let i0 = add_v(a);
        let i1 = add_v(b);
        let i2 = add_v(c);
        if i0 != i1 && i1 != i2 && i2 != i0 {
            faces.push(vec![i0, i1, i2]);
        }
    }
    Mesh::new(verts, faces)
}

fn import_stl_binary(stem: &str, bytes: &[u8]) -> Result<ImportedModel, String> {
    if bytes.len() < 84 {
        return Err("Binary STL too short".to_string());
    }
    let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let mut tris = Vec::with_capacity(tri_count.min(2_000_000));
    let mut off = 84usize;
    for _ in 0..tri_count {
        if off + 50 > bytes.len() {
            break;
        }
        let v0 = read_vec3_le(bytes, off + 12);
        let v1 = read_vec3_le(bytes, off + 24);
        let v2 = read_vec3_le(bytes, off + 36);
        tris.push((v0, v1, v2));
        off += 50;
    }
    if tris.is_empty() {
        return Err("Binary STL contained 0 triangles".to_string());
    }
    Ok(ImportedModel {
        format: "STL".to_string(),
        parts: vec![ImportedPart {
            name: stem.to_string(),
            mesh: weld_triangles(&tris),
            base_color: None,
        }],
    })
}

fn import_stl_ascii(stem: &str, src: &str) -> Result<ImportedModel, String> {
    let mut tris = Vec::new();
    let mut cur = Vec::with_capacity(3);
    for line in src.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("vertex ") {
            let mut it = rest.split_whitespace().filter_map(|t| t.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                cur.push(Vec3::new(x, y, z));
                if cur.len() == 3 {
                    tris.push((cur[0], cur[1], cur[2]));
                    cur.clear();
                }
            }
        }
    }
    if tris.is_empty() {
        return Err("ASCII STL contained 0 triangles".to_string());
    }
    Ok(ImportedModel {
        format: "STL".to_string(),
        parts: vec![ImportedPart {
            name: stem.to_string(),
            mesh: weld_triangles(&tris),
            base_color: None,
        }],
    })
}

// ============================================================================
// 3. GLB & GLTF 2.0 (Pure-Rust JSON + Base64 + Node Hierarchy + PBR Colors)
// ============================================================================

fn import_glb(stem: &str, bytes: &[u8]) -> Result<ImportedModel, String> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err("Invalid GLB magic header".to_string());
    }
    let version = read_u32_le(bytes, 4);
    if version != 2 {
        return Err(format!("Unsupported glTF version {} (only glTF 2.0 supported)", version));
    }
    let total_len = (read_u32_le(bytes, 8) as usize).min(bytes.len());
    let mut pos = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;

    while pos + 8 <= total_len {
        let chunk_len = read_u32_le(bytes, pos) as usize;
        let chunk_type = read_u32_le(bytes, pos + 4);
        pos += 8;
        if pos + chunk_len > bytes.len() {
            break;
        }
        let chunk_data = &bytes[pos..pos + chunk_len];
        match chunk_type {
            0x4E4F534A => json_slice = Some(chunk_data),
            0x004E4942 => bin_slice = Some(chunk_data),
            _ => {}
        }
        pos += chunk_len;
    }

    let json_bytes = json_slice.ok_or_else(|| "GLB missing JSON chunk".to_string())?;
    let json_str = std::str::from_utf8(json_bytes).map_err(|_| "Invalid UTF-8 in GLB JSON".to_string())?;
    let mut model = import_gltf_json(stem, json_str, bin_slice)?;
    model.format = "GLB".to_string();
    Ok(model)
}

fn import_gltf_json(stem: &str, json_str: &str, glb_bin: Option<&[u8]>) -> Result<ImportedModel, String> {
    let root = JsonParser::new(json_str).parse()?;
    let obj = root.as_obj().ok_or("glTF root is not a JSON object")?;

    let mut buffers: Vec<Vec<u8>> = Vec::new();
    if let Some(bufs) = obj.get("buffers").and_then(|v| v.as_arr()) {
        for (i, b) in bufs.iter().enumerate() {
            if let Some(uri) = b.get("uri").and_then(|v| v.as_str()) {
                if let Some(b64) = uri.split(";base64,").nth(1) {
                    buffers.push(decode_base64(b64));
                } else if i == 0 {
                    buffers.push(glb_bin.map(|s| s.to_vec()).unwrap_or_default());
                } else {
                    buffers.push(Vec::new());
                }
            } else if i == 0 {
                buffers.push(glb_bin.map(|s| s.to_vec()).unwrap_or_default());
            } else {
                buffers.push(Vec::new());
            }
        }
    } else if let Some(bin) = glb_bin {
        buffers.push(bin.to_vec());
    }

    let buffer_views = obj.get("bufferViews").and_then(|v| v.as_arr()).cloned().unwrap_or_default();
    let accessors = obj.get("accessors").and_then(|v| v.as_arr()).cloned().unwrap_or_default();
    let meshes = obj.get("meshes").and_then(|v| v.as_arr()).cloned().unwrap_or_default();
    let materials = obj.get("materials").and_then(|v| v.as_arr()).cloned().unwrap_or_default();
    let nodes = obj.get("nodes").and_then(|v| v.as_arr()).cloned().unwrap_or_default();

    if meshes.is_empty() {
        return Err("glTF contains no meshes".to_string());
    }

    let mut world_mats: Vec<Mat4> = vec![Mat4::IDENTITY; nodes.len()];
    let mut is_child = vec![false; nodes.len()];
    for n in &nodes {
        if let Some(children) = n.get("children").and_then(|v| v.as_arr()) {
            for c in children {
                if let Some(ci) = c.as_usize() {
                    if ci < is_child.len() {
                        is_child[ci] = true;
                    }
                }
            }
        }
    }
    fn compute_node_mats(idx: usize, parent: Mat4, nodes: &[JsonVal], out: &mut [Mat4], depth: usize) {
        if idx >= nodes.len() || depth > 64 {
            return;
        }
        let local = gltf_node_matrix(&nodes[idx]);
        let world = parent.mul_mat4(local);
        out[idx] = world;
        if let Some(children) = nodes[idx].get("children").and_then(|v| v.as_arr()) {
            for c in children {
                if let Some(ci) = c.as_usize() {
                    compute_node_mats(ci, world, nodes, out, depth + 1);
                }
            }
        }
    }
    for i in 0..nodes.len() {
        if !is_child[i] {
            compute_node_mats(i, Mat4::IDENTITY, &nodes, &mut world_mats, 0);
        }
    }

    let mut instances: Vec<(usize, Mat4, String)> = Vec::new();
    for (ni, n) in nodes.iter().enumerate() {
        if let Some(mi) = n.get("mesh").and_then(|v| v.as_usize()) {
            if mi < meshes.len() {
                let name = n
                    .get("name")
                    .and_then(|v| v.as_str())
                    .or_else(|| meshes[mi].get("name").and_then(|v| v.as_str()))
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("{}_{}", stem, instances.len() + 1));
                instances.push((mi, world_mats[ni], name));
            }
        }
    }
    if instances.is_empty() {
        for (mi, m) in meshes.iter().enumerate() {
            let name = m
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{}_{}", stem, mi + 1));
            instances.push((mi, Mat4::IDENTITY, name));
        }
    }

    let mut parts: Vec<ImportedPart> = Vec::new();
    for (mi, xform, inst_name) in instances {
        let Some(prims) = meshes[mi].get("primitives").and_then(|v| v.as_arr()) else {
            continue;
        };
        let mut verts: Vec<Vec3> = Vec::new();
        let mut uvs: Vec<Vec2> = Vec::new();
        let mut colors: Vec<Color> = Vec::new();
        let mut faces: Vec<Vec<usize>> = Vec::new();
        let mut part_color: Option<Color> = None;

        for prim in prims {
            let mode = prim.get("mode").and_then(|v| v.as_usize()).unwrap_or(4);
            if mode != 4 && mode != 5 && mode != 6 {
                continue;
            }
            let Some(attrs) = prim.get("attributes") else { continue; };
            let Some(pos_acc) = attrs.get("POSITION").and_then(|v| v.as_usize()) else { continue; };
            let raw_pos = gltf_read_vec3_accessor(pos_acc, &accessors, &buffer_views, &buffers);
            if raw_pos.is_empty() {
                continue;
            }
            let base = verts.len();
            for p in &raw_pos {
                verts.push(xform.transform_point(*p));
            }

            if let Some(uv_acc) = attrs.get("TEXCOORD_0").and_then(|v| v.as_usize()) {
                let raw_uv = gltf_read_vec2_accessor(uv_acc, &accessors, &buffer_views, &buffers);
                for i in 0..raw_pos.len() {
                    uvs.push(raw_uv.get(i).copied().unwrap_or(Vec2::ZERO));
                }
            } else {
                for _ in 0..raw_pos.len() {
                    uvs.push(Vec2::ZERO);
                }
            }

            let mat_col = prim
                .get("material")
                .and_then(|v| v.as_usize())
                .and_then(|idx| materials.get(idx))
                .and_then(|mat| mat.get("pbrMetallicRoughness"))
                .and_then(|pbr| pbr.get("baseColorFactor"))
                .and_then(|arr| arr.as_arr())
                .and_then(|a| {
                    if a.len() >= 3 {
                        Some(Color {
                            r: a[0].as_f32().unwrap_or(0.8),
                            g: a[1].as_f32().unwrap_or(0.8),
                            b: a[2].as_f32().unwrap_or(0.8),
                            a: a.get(3).and_then(|v| v.as_f32()).unwrap_or(1.0),
                        })
                    } else {
                        None
                    }
                });
            if part_color.is_none() {
                part_color = mat_col;
            }

            if let Some(col_acc) = attrs.get("COLOR_0").and_then(|v| v.as_usize()) {
                let raw_col = gltf_read_color_accessor(col_acc, &accessors, &buffer_views, &buffers);
                for i in 0..raw_pos.len() {
                    colors.push(raw_col.get(i).copied().unwrap_or(Color::WHITE));
                }
            } else {
                for _ in 0..raw_pos.len() {
                    colors.push(Color::WHITE);
                }
            }

            let indices: Vec<usize> = if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_usize()) {
                gltf_read_indices_accessor(idx_acc, &accessors, &buffer_views, &buffers)
            } else {
                (0..raw_pos.len()).collect()
            };

            match mode {
                4 => {
                    for chunk in indices.chunks_exact(3) {
                        let (a, b, c) = (base + chunk[0], base + chunk[1], base + chunk[2]);
                        if a < verts.len() && b < verts.len() && c < verts.len() {
                            faces.push(vec![a, b, c]);
                        }
                    }
                }
                5 => {
                    for i in 0..indices.len().saturating_sub(2) {
                        let (a, b, c) = if i % 2 == 0 {
                            (base + indices[i], base + indices[i + 1], base + indices[i + 2])
                        } else {
                            (base + indices[i + 1], base + indices[i], base + indices[i + 2])
                        };
                        if a < verts.len() && b < verts.len() && c < verts.len() {
                            faces.push(vec![a, b, c]);
                        }
                    }
                }
                6 => {
                    for i in 1..indices.len().saturating_sub(1) {
                        let (a, b, c) = (base + indices[0], base + indices[i], base + indices[i + 1]);
                        if a < verts.len() && b < verts.len() && c < verts.len() {
                            faces.push(vec![a, b, c]);
                        }
                    }
                }
                _ => {}
            }
        }

        if !verts.is_empty() && !faces.is_empty() {
            let mut mesh = Mesh::new(verts, faces);
            if uvs.iter().any(|u| u.x != 0.0 || u.y != 0.0) && uvs.len() == mesh.vertices.len() {
                mesh.uvs = uvs;
            }
            if colors.len() == mesh.vertices.len() {
                mesh.colors = colors;
            }
            parts.push(ImportedPart {
                name: inst_name,
                mesh,
                base_color: part_color,
            });
        }
    }

    if parts.is_empty() {
        return Err("glTF contained no decodable mesh primitives (external .bin files require self-contained .glb or embedded data URIs)".to_string());
    }

    Ok(ImportedModel {
        format: "glTF".to_string(),
        parts,
    })
}

fn gltf_node_matrix(node: &JsonVal) -> Mat4 {
    if let Some(m) = node.get("matrix").and_then(|v| v.as_arr()) {
        if m.len() == 16 {
            let mut cols = [[0.0f32; 4]; 4];
            for c in 0..4 {
                for r in 0..4 {
                    cols[c][r] = m[c * 4 + r].as_f32().unwrap_or(if c == r { 1.0 } else { 0.0 });
                }
            }
            return Mat4 { m: cols };
        }
    }
    let t = node
        .get("translation")
        .and_then(|v| v.as_arr())
        .map(|a| {
            Vec3::new(
                a.first().and_then(|v| v.as_f32()).unwrap_or(0.0),
                a.get(1).and_then(|v| v.as_f32()).unwrap_or(0.0),
                a.get(2).and_then(|v| v.as_f32()).unwrap_or(0.0),
            )
        })
        .unwrap_or(Vec3::ZERO);
    let q = node
        .get("rotation")
        .and_then(|v| v.as_arr())
        .map(|a| {
            [
                a.first().and_then(|v| v.as_f32()).unwrap_or(0.0),
                a.get(1).and_then(|v| v.as_f32()).unwrap_or(0.0),
                a.get(2).and_then(|v| v.as_f32()).unwrap_or(0.0),
                a.get(3).and_then(|v| v.as_f32()).unwrap_or(1.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = node
        .get("scale")
        .and_then(|v| v.as_arr())
        .map(|a| {
            Vec3::new(
                a.first().and_then(|v| v.as_f32()).unwrap_or(1.0),
                a.get(1).and_then(|v| v.as_f32()).unwrap_or(1.0),
                a.get(2).and_then(|v| v.as_f32()).unwrap_or(1.0),
            )
        })
        .unwrap_or(Vec3::ONE);

    let [qx, qy, qz, qw] = q;
    let xx = qx * qx;
    let yy = qy * qy;
    let zz = qz * qz;
    let xy = qx * qy;
    let xz = qx * qz;
    let yz = qy * qz;
    let wx = qw * qx;
    let wy = qw * qy;
    let wz = qw * qz;

    Mat4 {
        m: [
            [(1.0 - 2.0 * (yy + zz)) * s.x, (2.0 * (xy + wz)) * s.x, (2.0 * (xz - wy)) * s.x, 0.0],
            [(2.0 * (xy - wz)) * s.y, (1.0 - 2.0 * (xx + zz)) * s.y, (2.0 * (yz + wx)) * s.y, 0.0],
            [(2.0 * (xz + wy)) * s.z, (2.0 * (yz - wx)) * s.z, (1.0 - 2.0 * (xx + yy)) * s.z, 0.0],
            [t.x, t.y, t.z, 1.0],
        ],
    }
}

fn gltf_accessor_slice<'a>(
    acc_idx: usize,
    accessors: &[JsonVal],
    buffer_views: &[JsonVal],
    buffers: &'a [Vec<u8>],
) -> Option<(&'a [u8], usize, usize, usize, usize)> {
    let acc = accessors.get(acc_idx)?;
    let bv_idx = acc.get("bufferView")?.as_usize()?;
    let bv = buffer_views.get(bv_idx)?;
    let buf_idx = bv.get("buffer").and_then(|v| v.as_usize()).unwrap_or(0);
    let buf = buffers.get(buf_idx)?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_usize()).unwrap_or(0);
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_usize()).unwrap_or(0);
    let start = bv_off + acc_off;
    let count = acc.get("count")?.as_usize()?;
    let comp_type = acc.get("componentType")?.as_usize()?;
    let stride = bv.get("byteStride").and_then(|v| v.as_usize()).unwrap_or(0);
    if start >= buf.len() {
        return None;
    }
    Some((&buf[start..], count, comp_type, stride, acc_idx))
}

fn gltf_read_vec3_accessor(acc_idx: usize, accessors: &[JsonVal], bvs: &[JsonVal], bufs: &[Vec<u8>]) -> Vec<Vec3> {
    let Some((slice, count, comp, stride, _)) = gltf_accessor_slice(acc_idx, accessors, bvs, bufs) else {
        return Vec::new();
    };
    if comp != 5126 {
        return Vec::new();
    }
    let step = if stride >= 12 { stride } else { 12 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * step;
        if off + 12 > slice.len() {
            break;
        }
        out.push(read_vec3_le(slice, off));
    }
    out
}

fn gltf_read_vec2_accessor(acc_idx: usize, accessors: &[JsonVal], bvs: &[JsonVal], bufs: &[Vec<u8>]) -> Vec<Vec2> {
    let Some((slice, count, comp, stride, _)) = gltf_accessor_slice(acc_idx, accessors, bvs, bufs) else {
        return Vec::new();
    };
    if comp != 5126 {
        return Vec::new();
    }
    let step = if stride >= 8 { stride } else { 8 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * step;
        if off + 8 > slice.len() {
            break;
        }
        out.push(Vec2::new(read_f32_le(slice, off), read_f32_le(slice, off + 4)));
    }
    out
}

fn gltf_read_color_accessor(acc_idx: usize, accessors: &[JsonVal], bvs: &[JsonVal], bufs: &[Vec<u8>]) -> Vec<Color> {
    let Some((slice, count, comp, stride, _)) = gltf_accessor_slice(acc_idx, accessors, bvs, bufs) else {
        return Vec::new();
    };
    let is_vec4 = accessors
        .get(acc_idx)
        .and_then(|a| a.get("type"))
        .and_then(|v| v.as_str())
        == Some("VEC4");
    let comps = if is_vec4 { 4 } else { 3 };
    let mut out = Vec::with_capacity(count);
    match comp {
        5126 => {
            let step = if stride >= comps * 4 { stride } else { comps * 4 };
            for i in 0..count {
                let off = i * step;
                if off + comps * 4 > slice.len() { break; }
                let r = read_f32_le(slice, off);
                let g = read_f32_le(slice, off + 4);
                let b = read_f32_le(slice, off + 8);
                let a = if is_vec4 { read_f32_le(slice, off + 12) } else { 1.0 };
                out.push(Color { r, g, b, a });
            }
        }
        5121 => {
            let step = if stride >= comps { stride } else { comps };
            for i in 0..count {
                let off = i * step;
                if off + comps > slice.len() { break; }
                let r = slice[off] as f32 / 255.0;
                let g = slice[off + 1] as f32 / 255.0;
                let b = slice[off + 2] as f32 / 255.0;
                let a = if is_vec4 { slice[off + 3] as f32 / 255.0 } else { 1.0 };
                out.push(Color { r, g, b, a });
            }
        }
        5123 => {
            let step = if stride >= comps * 2 { stride } else { comps * 2 };
            for i in 0..count {
                let off = i * step;
                if off + comps * 2 > slice.len() { break; }
                let r = read_u16_le(slice, off) as f32 / 65535.0;
                let g = read_u16_le(slice, off + 2) as f32 / 65535.0;
                let b = read_u16_le(slice, off + 4) as f32 / 65535.0;
                let a = if is_vec4 { read_u16_le(slice, off + 6) as f32 / 65535.0 } else { 1.0 };
                out.push(Color { r, g, b, a });
            }
        }
        _ => {}
    }
    out
}

fn gltf_read_indices_accessor(acc_idx: usize, accessors: &[JsonVal], bvs: &[JsonVal], bufs: &[Vec<u8>]) -> Vec<usize> {
    let Some((slice, count, comp, stride, _)) = gltf_accessor_slice(acc_idx, accessors, bvs, bufs) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(count);
    match comp {
        5121 => {
            let step = stride.max(1);
            for i in 0..count {
                let off = i * step;
                if off < slice.len() { out.push(slice[off] as usize); }
            }
        }
        5123 => {
            let step = if stride >= 2 { stride } else { 2 };
            for i in 0..count {
                let off = i * step;
                if off + 2 <= slice.len() { out.push(read_u16_le(slice, off) as usize); }
            }
        }
        5125 => {
            let step = if stride >= 4 { stride } else { 4 };
            for i in 0..count {
                let off = i * step;
                if off + 4 <= slice.len() { out.push(read_u32_le(slice, off) as usize); }
            }
        }
        _ => {}
    }
    out
}

// ============================================================================
// 4. AUTODESK FBX 7.x (ASCII + Binary including zlib-compressed arrays!)
// ============================================================================

fn import_fbx_ascii(stem: &str, src: &str) -> Result<ImportedModel, String> {
    let mut parts: Vec<ImportedPart> = Vec::new();
    let mut search_from = 0usize;

    while let Some(rel) = src[search_from..].find("Geometry:") {
        let g_start = search_from + rel;
        let Some(open_rel) = src[g_start..].find('{') else { break; };
        let header = &src[g_start..g_start + open_rel];
        let body_start = g_start + open_rel + 1;
        let body_end = find_matching_brace(src, body_start).unwrap_or(src.len());
        let body = &src[body_start..body_end];
        search_from = body_end;

        let mut name = format!("{}_{}", stem, parts.len() + 1);
        if let Some(q1) = header.find('"') {
            if let Some(q2) = header[q1 + 1..].find('"') {
                let raw = &header[q1 + 1..q1 + 1 + q2];
                let clean = raw.split("::").last().unwrap_or(raw).trim();
                if !clean.is_empty() && clean != "Mesh" {
                    name = clean.to_string();
                }
            }
        }

        let verts_raw = extract_fbx_ascii_array(body, "Vertices:");
        let idx_raw = extract_fbx_ascii_array(body, "PolygonVertexIndex:");
        if verts_raw.len() < 9 || idx_raw.len() < 3 {
            continue;
        }
        let verts: Vec<Vec3> = verts_raw
            .chunks_exact(3)
            .map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32))
            .collect();
        let indices: Vec<i32> = idx_raw.into_iter().map(|v| v as i32).collect();
        let faces = decode_fbx_polygon_indices(&indices, verts.len());
        if !faces.is_empty() {
            parts.push(ImportedPart {
                name,
                mesh: Mesh::new(verts, faces),
                base_color: None,
            });
        }
    }

    if parts.is_empty() {
        return Err("FBX ASCII contained no Geometry meshes".to_string());
    }
    Ok(ImportedModel {
        format: "FBX".to_string(),
        parts,
    })
}

fn find_matching_brace(s: &str, start_after_open: usize) -> Option<usize> {
    let mut depth = 1i32;
    let bytes = s.as_bytes();
    let mut i = start_after_open;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_str = !in_str;
        } else if !in_str {
            if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

fn extract_fbx_ascii_array(body: &str, key: &str) -> Vec<f64> {
    let Some(kpos) = body.find(key) else { return Vec::new(); };
    let rest = &body[kpos + key.len()..];
    let Some(open) = rest.find('{') else { return Vec::new(); };
    let Some(close) = find_matching_brace(rest, open + 1) else { return Vec::new(); };
    let inside = &rest[open + 1..close];
    let data = inside.find("a:").map(|p| &inside[p + 2..]).unwrap_or(inside);
    data.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect()
}

fn decode_fbx_polygon_indices(indices: &[i32], num_verts: usize) -> Vec<Vec<usize>> {
    let mut faces = Vec::new();
    let mut cur = Vec::new();
    for &raw in indices {
        let (idx, end_face) = if raw < 0 {
            ((-raw - 1) as usize, true)
        } else {
            (raw as usize, false)
        };
        if idx < num_verts {
            cur.push(idx);
        }
        if end_face {
            if cur.len() >= 3 {
                faces.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    faces
}

fn import_fbx_binary(stem: &str, bytes: &[u8]) -> Result<ImportedModel, String> {
    if bytes.len() < 27 {
        return Err("Binary FBX too short".to_string());
    }
    let version = read_u32_le(bytes, 23);
    let is_64 = version >= 7500;
    let mut pos = 27usize;
    let mut parts: Vec<ImportedPart> = Vec::new();

    fn parse_nodes(
        bytes: &[u8],
        pos: &mut usize,
        end: usize,
        is_64: bool,
        stem: &str,
        parts: &mut Vec<ImportedPart>,
        cur_verts: &mut Vec<Vec3>,
        cur_indices: &mut Vec<i32>,
        in_geometry: bool,
        geo_name: &str,
    ) {
        let header_size = if is_64 { 25 } else { 13 };
        while *pos + header_size <= end {
            let (end_offset, num_props, prop_list_len, name_len) = if is_64 {
                let e = read_u64_le(bytes, *pos) as usize;
                let np = read_u64_le(bytes, *pos + 8) as usize;
                let pl = read_u64_le(bytes, *pos + 16) as usize;
                let nl = bytes[*pos + 24] as usize;
                *pos += 25;
                (e, np, pl, nl)
            } else {
                let e = read_u32_le(bytes, *pos) as usize;
                let np = read_u32_le(bytes, *pos + 4) as usize;
                let pl = read_u32_le(bytes, *pos + 8) as usize;
                let nl = bytes[*pos + 12] as usize;
                *pos += 13;
                (e, np, pl, nl)
            };

            if end_offset == 0 && num_props == 0 && prop_list_len == 0 && name_len == 0 {
                break;
            }
            if *pos + name_len > bytes.len() || end_offset > bytes.len() || end_offset < *pos {
                break;
            }
            let name = String::from_utf8_lossy(&bytes[*pos..*pos + name_len]).to_string();
            *pos += name_len;
            let prop_start = *pos;
            let prop_end = (prop_start + prop_list_len).min(end_offset);

            if name == "Geometry" {
                let mut gname = format!("{}_{}", stem, parts.len() + 1);
                let mut p = prop_start;
                for _ in 0..num_props {
                    if p >= prop_end { break; }
                    if let Some(s) = read_fbx_prop_string(bytes, &mut p, prop_end) {
                        let clean = s.split('\0').next().unwrap_or(&s).trim();
                        if !clean.is_empty() && clean != "Mesh" {
                            gname = clean.to_string();
                            break;
                        }
                    }
                }
                let mut g_verts = Vec::new();
                let mut g_idx = Vec::new();
                *pos = prop_end;
                parse_nodes(bytes, pos, end_offset, is_64, stem, parts, &mut g_verts, &mut g_idx, true, &gname);
                if !g_verts.is_empty() && !g_idx.is_empty() {
                    let faces = decode_fbx_polygon_indices(&g_idx, g_verts.len());
                    if !faces.is_empty() {
                        parts.push(ImportedPart {
                            name: gname,
                            mesh: Mesh::new(g_verts, faces),
                            base_color: None,
                        });
                    }
                }
            } else if in_geometry && name == "Vertices" && num_props >= 1 {
                if let Some(vals) = read_fbx_prop_f64_array(bytes, prop_start, prop_end) {
                    *cur_verts = vals
                        .chunks_exact(3)
                        .map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32))
                        .collect();
                }
            } else if in_geometry && name == "PolygonVertexIndex" && num_props >= 1 {
                if let Some(vals) = read_fbx_prop_i32_array(bytes, prop_start, prop_end) {
                    *cur_indices = vals;
                }
            } else if prop_end < end_offset {
                *pos = prop_end;
                parse_nodes(bytes, pos, end_offset, is_64, stem, parts, cur_verts, cur_indices, in_geometry, geo_name);
            }

            *pos = end_offset;
        }
    }

    let mut dummy_v = Vec::new();
    let mut dummy_i = Vec::new();
    parse_nodes(bytes, &mut pos, bytes.len(), is_64, stem, &mut parts, &mut dummy_v, &mut dummy_i, false, stem);

    if parts.is_empty() {
        return Err("Binary FBX contained no decodable mesh geometry".to_string());
    }
    Ok(ImportedModel {
        format: "FBX".to_string(),
        parts,
    })
}

fn read_fbx_prop_string(bytes: &[u8], pos: &mut usize, end: usize) -> Option<String> {
    if *pos >= end { return None; }
    let tag = bytes[*pos];
    *pos += 1;
    match tag {
        b'Y' => { *pos += 2; None }
        b'C' => { *pos += 1; None }
        b'I' | b'F' => { *pos += 4; None }
        b'D' | b'L' => { *pos += 8; None }
        b'S' | b'R' => {
            if *pos + 4 > end { return None; }
            let len = read_u32_le(bytes, *pos) as usize;
            *pos += 4;
            if *pos + len > end { *pos = end; return None; }
            let s = if tag == b'S' {
                Some(String::from_utf8_lossy(&bytes[*pos..*pos + len]).to_string())
            } else {
                None
            };
            *pos += len;
            s
        }
        b'f' | b'd' | b'l' | b'i' | b'b' => {
            if *pos + 12 > end { *pos = end; return None; }
            let comp_len = read_u32_le(bytes, *pos + 8) as usize;
            *pos = (*pos + 12 + comp_len).min(end);
            None
        }
        _ => { *pos = end; None }
    }
}

fn decode_fbx_array_bytes(bytes: &[u8], start: usize, end: usize) -> Option<(u8, usize, Vec<u8>)> {
    if start + 13 > end { return None; }
    let tag = bytes[start];
    let arr_len = read_u32_le(bytes, start + 1) as usize;
    let encoding = read_u32_le(bytes, start + 5);
    let comp_len = read_u32_le(bytes, start + 9) as usize;
    let data_start = start + 13;
    if data_start + comp_len > end { return None; }
    let raw = &bytes[data_start..data_start + comp_len];
    if encoding == 0 {
        Some((tag, arr_len, raw.to_vec()))
    } else if encoding == 1 {
        let dec = zlib_decompress(raw).ok()?;
        Some((tag, arr_len, dec))
    } else {
        None
    }
}

fn read_fbx_prop_f64_array(bytes: &[u8], start: usize, end: usize) -> Option<Vec<f64>> {
    let (tag, count, raw) = decode_fbx_array_bytes(bytes, start, end)?;
    match tag {
        b'd' => {
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let o = i * 8;
                if o + 8 > raw.len() { break; }
                out.push(f64::from_le_bytes(raw[o..o + 8].try_into().ok()?));
            }
            Some(out)
        }
        b'f' => {
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let o = i * 4;
                if o + 4 > raw.len() { break; }
                out.push(read_f32_le(&raw, o) as f64);
            }
            Some(out)
        }
        _ => None,
    }
}

fn read_fbx_prop_i32_array(bytes: &[u8], start: usize, end: usize) -> Option<Vec<i32>> {
    let (tag, count, raw) = decode_fbx_array_bytes(bytes, start, end)?;
    if tag != b'i' { return None; }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * 4;
        if o + 4 > raw.len() { break; }
        out.push(i32::from_le_bytes(raw[o..o + 4].try_into().ok()?));
    }
    Some(out)
}

// ============================================================================
// 5. STANFORD PLY (ASCII + Binary Little-Endian + Binary Big-Endian)
// ============================================================================

#[derive(Clone, Copy)]
enum PlyFormat { Ascii, BinLe, BinBe }

#[derive(Clone, Copy)]
enum PlyScalar { I8, U8, I16, U16, I32, U32, F32, F64 }

impl PlyScalar {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "char" | "int8" => Some(Self::I8),
            "uchar" | "uint8" => Some(Self::U8),
            "short" | "int16" => Some(Self::I16),
            "ushort" | "uint16" => Some(Self::U16),
            "int" | "int32" => Some(Self::I32),
            "uint" | "uint32" => Some(Self::U32),
            "float" | "float32" => Some(Self::F32),
            "double" | "float64" => Some(Self::F64),
            _ => None,
        }
    }
    fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }
    fn read_f32(self, b: &[u8], off: usize, be: bool) -> f32 {
        match self {
            Self::I8 => (b[off] as i8) as f32,
            Self::U8 => b[off] as f32,
            Self::I16 => (if be { i16::from_be_bytes([b[off], b[off + 1]]) } else { i16::from_le_bytes([b[off], b[off + 1]]) }) as f32,
            Self::U16 => (if be { u16::from_be_bytes([b[off], b[off + 1]]) } else { u16::from_le_bytes([b[off], b[off + 1]]) }) as f32,
            Self::I32 => (if be { i32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) } else { i32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) }) as f32,
            Self::U32 => (if be { u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) } else { u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) }) as f32,
            Self::F32 => if be { f32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) } else { f32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) },
            Self::F64 => (if be { f64::from_be_bytes(b[off..off + 8].try_into().unwrap()) } else { f64::from_le_bytes(b[off..off + 8].try_into().unwrap()) }) as f32,
        }
    }
    fn read_usize(self, b: &[u8], off: usize, be: bool) -> usize {
        self.read_f32(b, off, be).max(0.0) as usize
    }
}

fn import_ply(stem: &str, bytes: &[u8]) -> Result<ImportedModel, String> {
    let header_end_marker = b"end_header";
    let marker_pos = bytes
        .windows(header_end_marker.len())
        .position(|w| w == header_end_marker)
        .ok_or("PLY missing end_header")?;
    let mut data_start = marker_pos + header_end_marker.len();
    if data_start < bytes.len() && bytes[data_start] == b'\r' { data_start += 1; }
    if data_start < bytes.len() && bytes[data_start] == b'\n' { data_start += 1; }

    let header = String::from_utf8_lossy(&bytes[..marker_pos]);
    let mut fmt = PlyFormat::Ascii;
    let mut v_count = 0usize;
    let mut f_count = 0usize;
    let mut cur_elem = "";
    let mut v_props: Vec<(String, PlyScalar)> = Vec::new();
    let mut f_list: (PlyScalar, PlyScalar) = (PlyScalar::U8, PlyScalar::I32);

    for line in header.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.is_empty() { continue; }
        match toks[0] {
            "format" if toks.len() >= 2 => {
                fmt = match toks[1] {
                    "binary_little_endian" => PlyFormat::BinLe,
                    "binary_big_endian" => PlyFormat::BinBe,
                    _ => PlyFormat::Ascii,
                };
            }
            "element" if toks.len() >= 3 => {
                cur_elem = toks[1];
                let cnt = toks[2].parse::<usize>().unwrap_or(0);
                if cur_elem == "vertex" { v_count = cnt; }
                else if cur_elem == "face" { f_count = cnt; }
            }
            "property" if cur_elem == "vertex" && toks.len() >= 3 => {
                if let Some(ty) = PlyScalar::from_str(toks[1]) {
                    v_props.push((toks[2].to_string(), ty));
                }
            }
            "property" if cur_elem == "face" && toks.len() >= 5 && toks[1] == "list" => {
                if let (Some(c_ty), Some(i_ty)) = (PlyScalar::from_str(toks[2]), PlyScalar::from_str(toks[3])) {
                    f_list = (c_ty, i_ty);
                }
            }
            _ => {}
        }
    }

    if v_count == 0 {
        return Err("PLY header declared 0 vertices".to_string());
    }

    let ix = v_props.iter().position(|(n, _)| n == "x").unwrap_or(0);
    let iy = v_props.iter().position(|(n, _)| n == "y").unwrap_or(1);
    let iz = v_props.iter().position(|(n, _)| n == "z").unwrap_or(2);
    let iu = v_props.iter().position(|(n, _)| n == "s" || n == "u" || n == "texture_u");
    let iv = v_props.iter().position(|(n, _)| n == "t" || n == "v" || n == "texture_v");
    let ir = v_props.iter().position(|(n, _)| n == "red" || n == "r");
    let ig = v_props.iter().position(|(n, _)| n == "green" || n == "g");
    let ib = v_props.iter().position(|(n, _)| n == "blue" || n == "b");

    let mut verts = Vec::with_capacity(v_count);
    let mut uvs = Vec::with_capacity(v_count);
    let mut colors = Vec::with_capacity(v_count);
    let mut faces = Vec::with_capacity(f_count);

    match fmt {
        PlyFormat::Ascii => {
            let body = String::from_utf8_lossy(&bytes[data_start..]);
            let mut lines = body.lines().filter(|l| !l.trim().is_empty());
            for _ in 0..v_count {
                let Some(line) = lines.next() else { break; };
                let vals: Vec<f32> = line.split_whitespace().filter_map(|t| t.parse::<f32>().ok()).collect();
                if vals.len() <= ix.max(iy).max(iz) { continue; }
                verts.push(Vec3::new(vals[ix], vals[iy], vals[iz]));
                uvs.push(Vec2::new(
                    iu.and_then(|i| vals.get(i).copied()).unwrap_or(0.0),
                    iv.and_then(|i| vals.get(i).copied()).unwrap_or(0.0),
                ));
                if let (Some(ri), Some(gi), Some(bi)) = (ir, ig, ib) {
                    let r = vals.get(ri).copied().unwrap_or(255.0);
                    let g = vals.get(gi).copied().unwrap_or(255.0);
                    let b = vals.get(bi).copied().unwrap_or(255.0);
                    let div = if r > 1.0 || g > 1.0 || b > 1.0 { 255.0 } else { 1.0 };
                    colors.push(Color::rgb(r / div, g / div, b / div));
                } else {
                    colors.push(Color::WHITE);
                }
            }
            for _ in 0..f_count {
                let Some(line) = lines.next() else { break; };
                let nums: Vec<usize> = line.split_whitespace().filter_map(|t| t.parse::<usize>().ok()).collect();
                if nums.len() >= 4 {
                    let n = nums[0].min(nums.len() - 1);
                    let f: Vec<usize> = nums[1..1 + n].iter().copied().filter(|&i| i < verts.len()).collect();
                    if f.len() >= 3 { faces.push(f); }
                }
            }
        }
        PlyFormat::BinLe | PlyFormat::BinBe => {
            let be = matches!(fmt, PlyFormat::BinBe);
            let mut off = data_start;
            let mut vals = vec![0.0f32; v_props.len()];
            for _ in 0..v_count {
                for (pi, &(_, ty)) in v_props.iter().enumerate() {
                    let sz = ty.size();
                    if off + sz > bytes.len() { break; }
                    vals[pi] = ty.read_f32(bytes, off, be);
                    off += sz;
                }
                if vals.len() > ix.max(iy).max(iz) {
                    verts.push(Vec3::new(vals[ix], vals[iy], vals[iz]));
                    uvs.push(Vec2::new(
                        iu.map(|i| vals[i]).unwrap_or(0.0),
                        iv.map(|i| vals[i]).unwrap_or(0.0),
                    ));
                    if let (Some(ri), Some(gi), Some(bi)) = (ir, ig, ib) {
                        let (r, g, b) = (vals[ri], vals[gi], vals[bi]);
                        let div = if r > 1.0 || g > 1.0 || b > 1.0 { 255.0 } else { 1.0 };
                        colors.push(Color::rgb(r / div, g / div, b / div));
                    } else {
                        colors.push(Color::WHITE);
                    }
                }
            }
            let (c_ty, i_ty) = f_list;
            for _ in 0..f_count {
                if off + c_ty.size() > bytes.len() { break; }
                let n = c_ty.read_usize(bytes, off, be);
                off += c_ty.size();
                let mut f = Vec::with_capacity(n);
                for _ in 0..n {
                    if off + i_ty.size() > bytes.len() { break; }
                    let idx = i_ty.read_usize(bytes, off, be);
                    off += i_ty.size();
                    if idx < verts.len() { f.push(idx); }
                }
                if f.len() >= 3 { faces.push(f); }
            }
        }
    }

    let mut mesh = Mesh::new(verts, faces);
    if iu.is_some() && iv.is_some() && uvs.len() == mesh.vertices.len() {
        mesh.uvs = uvs;
    }
    if colors.len() == mesh.vertices.len() {
        mesh.colors = colors;
    }

    Ok(ImportedModel {
        format: "PLY".to_string(),
        parts: vec![ImportedPart {
            name: stem.to_string(),
            mesh,
            base_color: None,
        }],
    })
}

// ============================================================================
// 6. COLLADA (.dae)
// ============================================================================

fn import_dae(stem: &str, src: &str) -> Result<ImportedModel, String> {
    let mut parts: Vec<ImportedPart> = Vec::new();
    let mut pos = 0usize;

    while let Some(rel) = src[pos..].find("<geometry") {
        let g_start = pos + rel;
        let Some(g_end_rel) = src[g_start..].find("</geometry>") else { break; };
        let geo = &src[g_start..g_start + g_end_rel];
        pos = g_start + g_end_rel + 11;

        let name = extract_xml_attr(geo, "name")
            .or_else(|| extract_xml_attr(geo, "id"))
            .unwrap_or_else(|| format!("{}_{}", stem, parts.len() + 1));

        let floats = extract_dae_positions(geo);
        if floats.len() < 9 {
            continue;
        }
        let verts: Vec<Vec3> = floats
            .chunks_exact(3)
            .map(|c| Vec3::new(c[0], c[1], c[2]))
            .collect();

        let mut faces: Vec<Vec<usize>> = Vec::new();
        for tag in ["<triangles", "<polylist", "<polygons"] {
            let mut tpos = 0usize;
            while let Some(trel) = geo[tpos..].find(tag) {
                let ts = tpos + trel;
                let close_tag = match tag {
                    "<triangles" => "</triangles>",
                    "<polylist" => "</polylist>",
                    _ => "</polygons>",
                };
                let Some(te_rel) = geo[ts..].find(close_tag) else { break; };
                let block = &geo[ts..ts + te_rel];
                tpos = ts + te_rel + close_tag.len();

                let mut max_offset = 0usize;
                let mut vert_offset = 0usize;
                let mut ipos = 0usize;
                while let Some(irel) = block[ipos..].find("<input") {
                    let is = ipos + irel;
                    let Some(ie_rel) = block[is..].find('>') else { break; };
                    let inp = &block[is..is + ie_rel + 1];
                    ipos = is + ie_rel + 1;
                    let off = extract_xml_attr(inp, "offset")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(0);
                    max_offset = max_offset.max(off);
                    if inp.contains("VERTEX") || inp.contains("POSITION") {
                        vert_offset = off;
                    }
                }
                let stride = max_offset + 1;

                let vcounts: Vec<usize> = extract_xml_tag_text(block, "vcount")
                    .map(|t| t.split_whitespace().filter_map(|s| s.parse::<usize>().ok()).collect())
                    .unwrap_or_default();

                let mut ppos = 0usize;
                while let Some(prel) = block[ppos..].find("<p>") {
                    let ps = ppos + prel + 3;
                    let Some(pe_rel) = block[ps..].find("</p>") else { break; };
                    let ptext = &block[ps..ps + pe_rel];
                    ppos = ps + pe_rel + 4;

                    let nums: Vec<usize> = ptext.split_whitespace().filter_map(|s| s.parse::<usize>().ok()).collect();
                    if !vcounts.is_empty() {
                        let mut cursor = 0usize;
                        for &vc in &vcounts {
                            let mut f = Vec::with_capacity(vc);
                            for k in 0..vc {
                                let idx_pos = (cursor + k) * stride + vert_offset;
                                if let Some(&vi) = nums.get(idx_pos) {
                                    if vi < verts.len() { f.push(vi); }
                                }
                            }
                            cursor += vc;
                            if f.len() >= 3 { faces.push(f); }
                        }
                    } else if tag == "<polygons" {
                        let mut f = Vec::new();
                        let count = nums.len() / stride;
                        for k in 0..count {
                            let vi = nums[k * stride + vert_offset];
                            if vi < verts.len() { f.push(vi); }
                        }
                        if f.len() >= 3 { faces.push(f); }
                    } else {
                        let tri_stride = stride * 3;
                        for chunk in nums.chunks_exact(tri_stride) {
                            let a = chunk[vert_offset];
                            let b = chunk[stride + vert_offset];
                            let c = chunk[2 * stride + vert_offset];
                            if a < verts.len() && b < verts.len() && c < verts.len() {
                                faces.push(vec![a, b, c]);
                            }
                        }
                    }
                }
            }
        }

        if !faces.is_empty() {
            parts.push(ImportedPart {
                name,
                mesh: Mesh::new(verts, faces),
                base_color: None,
            });
        }
    }

    if parts.is_empty() {
        return Err("COLLADA (.dae) contained no decodable geometry".to_string());
    }
    Ok(ImportedModel {
        format: "DAE".to_string(),
        parts,
    })
}

fn extract_dae_positions(geo: &str) -> Vec<f32> {
    let mut pos = 0usize;
    let mut first_floats: Option<Vec<f32>> = None;
    while let Some(rel) = geo[pos..].find("<float_array") {
        let s = pos + rel;
        let Some(gt) = geo[s..].find('>') else { break; };
        let tag_head = &geo[s..s + gt + 1];
        let body_s = s + gt + 1;
        let Some(end_rel) = geo[body_s..].find("</float_array>") else { break; };
        let body = &geo[body_s..body_s + end_rel];
        pos = body_s + end_rel + 14;

        let vals: Vec<f32> = body.split_whitespace().filter_map(|t| t.parse::<f32>().ok()).collect();
        if tag_head.to_ascii_lowercase().contains("position") && vals.len() >= 9 {
            return vals;
        }
        if first_floats.is_none() && vals.len() >= 9 {
            first_floats = Some(vals);
        }
    }
    first_floats.unwrap_or_default()
}

fn extract_xml_attr(tag: &str, attr: &str) -> Option<String> {
    let pat = format!("{}=\"", attr);
    let s = tag.find(&pat)? + pat.len();
    let e = tag[s..].find('"')?;
    Some(tag[s..s + e].to_string())
}

fn extract_xml_tag_text<'a>(src: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let s = src.find(&open)? + open.len();
    let e = src[s..].find(&close)?;
    Some(&src[s..s + e])
}

// ============================================================================
// 7. OFF (Geomview Object File Format)
// ============================================================================

fn import_off(stem: &str, src: &str) -> Result<ImportedModel, String> {
    let mut lines = src
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty());

    let first = lines.next().ok_or("Empty OFF file")?;
    let counts_line = if first.ends_with("OFF") {
        lines.next().ok_or("OFF missing counts line")?
    } else if let Some(rest) = first.strip_prefix("OFF") {
        rest.trim()
    } else {
        return Err("Invalid OFF header".to_string());
    };

    let counts: Vec<usize> = counts_line
        .split_whitespace()
        .filter_map(|t| t.parse::<usize>().ok())
        .collect();
    if counts.len() < 2 {
        return Err("OFF header missing vertex/face counts".to_string());
    }
    let (v_cnt, f_cnt) = (counts[0], counts[1]);
    let mut verts = Vec::with_capacity(v_cnt);
    for _ in 0..v_cnt {
        let Some(l) = lines.next() else { break; };
        let mut it = l.split_whitespace().filter_map(|t| t.parse::<f32>().ok());
        if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
            verts.push(Vec3::new(x, y, z));
        }
    }
    let mut faces = Vec::with_capacity(f_cnt);
    for _ in 0..f_cnt {
        let Some(l) = lines.next() else { break; };
        let nums: Vec<usize> = l.split_whitespace().filter_map(|t| t.parse::<usize>().ok()).collect();
        if nums.len() >= 4 {
            let n = nums[0].min(nums.len() - 1);
            let f: Vec<usize> = nums[1..1 + n].iter().copied().filter(|&i| i < verts.len()).collect();
            if f.len() >= 3 { faces.push(f); }
        }
    }
    if verts.is_empty() || faces.is_empty() {
        return Err("OFF file contained no valid geometry".to_string());
    }
    Ok(ImportedModel {
        format: "OFF".to_string(),
        parts: vec![ImportedPart {
            name: stem.to_string(),
            mesh: Mesh::new(verts, faces),
            base_color: None,
        }],
    })
}

// ============================================================================
// 8. USD ASCII (.usda)
// ============================================================================

fn import_usda(stem: &str, src: &str) -> Result<ImportedModel, String> {
    let mut parts: Vec<ImportedPart> = Vec::new();
    let mut pos = 0usize;

    while let Some(rel) = src[pos..].find("def Mesh") {
        let m_start = pos + rel;
        let Some(open_rel) = src[m_start..].find('{') else { break; };
        let head = &src[m_start..m_start + open_rel];
        let body_start = m_start + open_rel + 1;
        let body_end = find_matching_brace(src, body_start).unwrap_or(src.len());
        let body = &src[body_start..body_end];
        pos = body_end;

        let name = head
            .find('"')
            .and_then(|q1| head[q1 + 1..].find('"').map(|q2| head[q1 + 1..q1 + 1 + q2].to_string()))
            .unwrap_or_else(|| format!("{}_{}", stem, parts.len() + 1));

        let pts_nums = extract_usda_bracket_nums(body, "points =");
        let counts: Vec<usize> = extract_usda_bracket_nums(body, "faceVertexCounts =")
            .into_iter()
            .map(|v| v.max(0.0) as usize)
            .collect();
        let indices: Vec<usize> = extract_usda_bracket_nums(body, "faceVertexIndices =")
            .into_iter()
            .map(|v| v.max(0.0) as usize)
            .collect();

        if pts_nums.len() < 9 || counts.is_empty() || indices.is_empty() {
            continue;
        }
        let verts: Vec<Vec3> = pts_nums
            .chunks_exact(3)
            .map(|c| Vec3::new(c[0], c[1], c[2]))
            .collect();
        let mut faces = Vec::with_capacity(counts.len());
        let mut cursor = 0usize;
        for vc in counts {
            if cursor + vc <= indices.len() && vc >= 3 {
                let f: Vec<usize> = indices[cursor..cursor + vc]
                    .iter()
                    .copied()
                    .filter(|&i| i < verts.len())
                    .collect();
                if f.len() >= 3 { faces.push(f); }
            }
            cursor += vc;
        }
        if !faces.is_empty() {
            parts.push(ImportedPart {
                name,
                mesh: Mesh::new(verts, faces),
                base_color: None,
            });
        }
    }

    if parts.is_empty() {
        return Err("USDA file contained no def Mesh blocks".to_string());
    }
    Ok(ImportedModel {
        format: "USDA".to_string(),
        parts,
    })
}

fn extract_usda_bracket_nums(body: &str, key: &str) -> Vec<f32> {
    let Some(kpos) = body.find(key) else { return Vec::new(); };
    let rest = &body[kpos + key.len()..];
    let Some(b1) = rest.find('[') else { return Vec::new(); };
    let Some(b2) = rest[b1 + 1..].find(']') else { return Vec::new(); };
    rest[b1 + 1..b1 + 1 + b2]
        .split(|c: char| matches!(c, ',' | '(' | ')' | ' ' | '\t' | '\n' | '\r'))
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect()
}

// ============================================================================
// MINIMAL ZERO-DEPENDENCY JSON PARSER (for glTF / GLB)
// ============================================================================

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(HashMap<String, JsonVal>),
}

impl JsonVal {
    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self { JsonVal::Num(n) => Some(*n), _ => None }
    }
    pub(crate) fn as_array(&self) -> Option<&[JsonVal]> {
        match self { JsonVal::Arr(a) => Some(a.as_slice()), _ => None }
    }
    fn as_obj(&self) -> Option<&HashMap<String, JsonVal>> {
        if let JsonVal::Obj(m) = self { Some(m) } else { None }
    }
    fn as_arr(&self) -> Option<&Vec<JsonVal>> {
        if let JsonVal::Arr(a) = self { Some(a) } else { None }
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        if let JsonVal::Str(s) = self { Some(s) } else { None }
    }
    fn as_f32(&self) -> Option<f32> {
        if let JsonVal::Num(n) = self { Some(*n as f32) } else { None }
    }
    fn as_usize(&self) -> Option<usize> {
        if let JsonVal::Num(n) = self { Some((*n).max(0.0) as usize) } else { None }
    }
    pub(crate) fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_obj()?.get(key)
    }
}

struct JsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self { Self { b: s.as_bytes(), i: 0 } }
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn parse(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        if self.i >= self.b.len() { return Err("Unexpected EOF in JSON".into()); }
        match self.b[self.i] {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => Ok(JsonVal::Str(self.parse_str()?)),
            b't' => { self.i += 4; Ok(JsonVal::Bool(true)) }
            b'f' => { self.i += 5; Ok(JsonVal::Bool(false)) }
            b'n' => { self.i += 4; Ok(JsonVal::Null) }
            b'-' | b'0'..=b'9' => self.parse_num(),
            c => Err(format!("Unexpected JSON char '{}'", c as char)),
        }
    }
    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.i += 1;
        let mut map = HashMap::new();
        loop {
            self.skip_ws();
            if self.i >= self.b.len() { return Err("Unterminated JSON object".into()); }
            if self.b[self.i] == b'}' { self.i += 1; return Ok(JsonVal::Obj(map)); }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.i < self.b.len() && self.b[self.i] == b':' { self.i += 1; }
            let val = self.parse()?;
            map.insert(key, val);
            self.skip_ws();
            if self.i < self.b.len() && self.b[self.i] == b',' { self.i += 1; }
        }
    }
    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.i += 1;
        let mut arr = Vec::new();
        loop {
            self.skip_ws();
            if self.i >= self.b.len() { return Err("Unterminated JSON array".into()); }
            if self.b[self.i] == b']' { self.i += 1; return Ok(JsonVal::Arr(arr)); }
            arr.push(self.parse()?);
            self.skip_ws();
            if self.i < self.b.len() && self.b[self.i] == b',' { self.i += 1; }
        }
    }
    fn parse_str(&mut self) -> Result<String, String> {
        if self.b.get(self.i) != Some(&b'"') { return Err("Expected '\"'".into()); }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'"' { return Ok(out); }
            if c == b'\\' && self.i < self.b.len() {
                let esc = self.b[self.i];
                self.i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' if self.i + 4 <= self.b.len() => {
                        let hex = std::str::from_utf8(&self.b[self.i..self.i + 4]).unwrap_or("0020");
                        if let Ok(cp) = u32::from_str_radix(hex, 16) {
                            if let Some(ch) = char::from_u32(cp) { out.push(ch); }
                        }
                        self.i += 4;
                    }
                    other => out.push(other as char),
                }
            } else {
                out.push(c as char);
            }
        }
        Err("Unterminated JSON string".into())
    }
    fn parse_num(&mut self) -> Result<JsonVal, String> {
        let start = self.i;
        while self.i < self.b.len()
            && matches!(self.b[self.i], b'-' | b'+' | b'0'..=b'9' | b'.' | b'e' | b'E')
        {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).unwrap_or("0");
        let n = s.parse::<f64>().map_err(|_| format!("Invalid JSON number '{}'", s))?;
        Ok(JsonVal::Num(n))
    }
}

// ============================================================================
// ZERO-DEPENDENCY BASE64 DECODER (for embedded .gltf buffers)
// ============================================================================

pub(crate) fn parse_json_str(s: &str) -> Result<JsonVal, String> {
    JsonParser::new(s).parse()
}

pub(crate) fn encode_base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i] as u32;
        let b1 = if i + 1 < data.len() { data[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if i + 1 < data.len() { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if i + 2 < data.len() { TABLE[(n & 63) as usize] as char } else { '=' });
        i += 3;
    }
    out
}

pub fn decode_base64(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buf = (buf << 6) | (v as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    out
}

// ============================================================================
// ZERO-DEPENDENCY RFC 1950/1951 ZLIB + DEFLATE INFLATER (for Binary FBX)
// ============================================================================

fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 6 {
        return Err("zlib stream too short".into());
    }
    let cmf = data[0];
    let flg = data[1];
    if (cmf & 0x0F) != 8 || (((cmf as u16) << 8 | flg as u16) % 31) != 0 {
        return Err("Invalid zlib header".into());
    }
    let mut start = 2usize;
    if (flg & 0x20) != 0 {
        start += 4;
    }
    if start >= data.len() {
        return Err("Truncated zlib stream".into());
    }
    inflate_raw(&data[start..])
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, bit_buf: 0, bit_cnt: 0 }
    }
    fn read_bits(&mut self, n: u8) -> Result<u32, String> {
        while self.bit_cnt < n {
            if self.pos >= self.data.len() {
                return Err("Unexpected EOF in DEFLATE stream".into());
            }
            self.bit_buf |= (self.data[self.pos] as u32) << self.bit_cnt;
            self.pos += 1;
            self.bit_cnt += 8;
        }
        let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
        let val = self.bit_buf & mask;
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Ok(val)
    }
    fn align_byte(&mut self) {
        let drop = self.bit_cnt & 7;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
    }
    fn read_u16_aligned(&mut self) -> Result<u16, String> {
        self.align_byte();
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }
}

struct HuffTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l > 15 { return Err("Invalid Huffman bit length".into()); }
            if l > 0 { counts[l as usize] += 1; }
        }
        let mut offsets = [0u16; 16];
        let mut sum = 0u16;
        for bits in 1..16 {
            offsets[bits] = sum;
            sum = sum.saturating_add(counts[bits]);
        }
        let mut symbols = vec![0u16; sum as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize] as usize;
                offsets[l as usize] += 1;
                if idx < symbols.len() {
                    symbols[idx] = sym as u16;
                }
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for len in 1..16 {
            code |= br.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[index + (code - first) as usize]);
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("Invalid Huffman code in DEFLATE stream".into())
    }
}

fn inflate_raw(data: &[u8]) -> Result<Vec<u8>, String> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31,
        35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2,
        3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193,
        257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6,
        7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
    ];
    const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

    let mut br = BitReader::new(data);
    let mut out = Vec::new();

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                let len = br.read_u16_aligned()? as usize;
                let _nlen = br.read_u16_aligned()?;
                for _ in 0..len {
                    out.push(br.read_bits(8)? as u8);
                }
            }
            1 | 2 => {
                let (lit_table, dist_table) = if btype == 1 {
                    let mut ll = [0u8; 288];
                    for v in &mut ll[0..144] { *v = 8; }
                    for v in &mut ll[144..256] { *v = 9; }
                    for v in &mut ll[256..280] { *v = 7; }
                    for v in &mut ll[280..288] { *v = 8; }
                    let dl = [5u8; 32];
                    (HuffTable::build(&ll)?, HuffTable::build(&dl)?)
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    let mut cl = [0u8; 19];
                    for i in 0..hclen {
                        cl[CL_ORDER[i]] = br.read_bits(3)? as u8;
                    }
                    let cl_table = HuffTable::build(&cl)?;
                    let mut lens = Vec::with_capacity(hlit + hdist);
                    while lens.len() < hlit + hdist {
                        let sym = cl_table.decode(&mut br)?;
                        match sym {
                            0..=15 => lens.push(sym as u8),
                            16 => {
                                let prev = *lens.last().ok_or("Invalid repeat in DEFLATE")?;
                                let rep = br.read_bits(2)? as usize + 3;
                                for _ in 0..rep { lens.push(prev); }
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                for _ in 0..rep { lens.push(0); }
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                for _ in 0..rep { lens.push(0); }
                            }
                            _ => return Err("Invalid code length symbol".into()),
                        }
                    }
                    (HuffTable::build(&lens[..hlit])?, HuffTable::build(&lens[hlit..hlit + hdist])?)
                };

                loop {
                    let sym = lit_table.decode(&mut br)? as usize;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else if sym <= 285 {
                        let li = sym - 257;
                        let length = LEN_BASE[li] + br.read_bits(LEN_EXTRA[li])? as usize;
                        let di = dist_table.decode(&mut br)? as usize;
                        if di >= 30 { return Err("Invalid distance code".into()); }
                        let dist = DIST_BASE[di] + br.read_bits(DIST_EXTRA[di])? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("Invalid LZ77 back-reference".into());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    } else {
                        return Err("Invalid literal/length symbol".into());
                    }
                }
            }
            _ => return Err("Invalid DEFLATE block type".into()),
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok(out)
}

// ============================================================================
// BYTE READING HELPERS
// ============================================================================

#[inline]
fn read_u16_le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
#[inline]
fn read_u32_le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
#[inline]
fn read_u64_le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7]])
}
#[inline]
fn read_f32_le(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
#[inline]
fn read_vec3_le(b: &[u8], o: usize) -> Vec3 {
    Vec3::new(read_f32_le(b, o), read_f32_le(b, o + 4), read_f32_le(b, o + 8))
}

// ============================================================================
// COMPREHENSIVE ROUND-TRIP & MULTI-FORMAT UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{export_fbx_ascii, export_glb, export_obj, export_stl_binary, export_usda};
    use crate::primitives;
    use crate::scene::Scene;

    fn sample_scene() -> Scene {
        let mut s = Scene::new();
        s.add_object("TestCube", primitives::cube(2.0));
        s
    }

    #[test]
    fn test_import_obj_roundtrip() {
        let s = sample_scene();
        let obj = export_obj(&s, None);
        let imp = import_model("cube.obj", obj.as_bytes(), true).unwrap();
        assert_eq!(imp.format, "OBJ");
        assert_eq!(imp.total_vertices(), 8);
        assert_eq!(imp.total_triangles(), 12);
    }

    #[test]
    fn test_import_glb_roundtrip() {
        let s = sample_scene();
        let glb = export_glb(&s);
        let imp = import_model("cube.glb", &glb, true).unwrap();
        assert_eq!(imp.format, "GLB");
        assert_eq!(imp.total_vertices(), 8);
        assert_eq!(imp.total_triangles(), 12);
    }

    #[test]
    fn test_import_gltf_embedded_base64() {
        let mut bin = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut b64 = String::new();
        for chunk in bin.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = *chunk.get(1).unwrap_or(&0) as u32;
            let b2 = *chunk.get(2).unwrap_or(&0) as u32;
            let n = (b0 << 16) | (b1 << 8) | b2;
            b64.push(TABLE[((n >> 18) & 63) as usize] as char);
            b64.push(TABLE[((n >> 12) & 63) as usize] as char);
            b64.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
            b64.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
        }
        let gltf = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"data:application/octet-stream;base64,{}","byteLength":36}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],"meshes":[{{"name":"Tri","primitives":[{{"attributes":{{"POSITION":0}}}}]}}]}}"#,
            b64
        );
        let imp = import_model("tri.gltf", gltf.as_bytes(), false).unwrap();
        assert_eq!(imp.format, "glTF");
        assert_eq!(imp.total_vertices(), 3);
        assert_eq!(imp.total_triangles(), 1);
    }

    #[test]
    fn test_import_fbx_ascii_roundtrip() {
        let s = sample_scene();
        let fbx = export_fbx_ascii(&s);
        let imp = import_model("cube.fbx", fbx.as_bytes(), true).unwrap();
        assert_eq!(imp.format, "FBX");
        assert_eq!(imp.total_vertices(), 8);
        assert_eq!(imp.total_triangles(), 12);
    }

    #[test]
    fn test_import_stl_binary_and_ascii() {
        let s = sample_scene();
        let stl_bin = export_stl_binary(&s);
        let imp_bin = import_model("cube.stl", &stl_bin, true).unwrap();
        assert_eq!(imp_bin.format, "STL");
        assert_eq!(imp_bin.total_vertices(), 8);
        assert_eq!(imp_bin.total_triangles(), 12);

        let stl_ascii = "solid tri\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid tri\n";
        let imp_asc = import_model("tri.stl", stl_ascii.as_bytes(), false).unwrap();
        assert_eq!(imp_asc.total_triangles(), 1);
    }

    #[test]
    fn test_import_ply_dae_off_usda() {
        let ply = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
        assert_eq!(import_model("t.ply", ply.as_bytes(), false).unwrap().total_triangles(), 1);

        let dae = r#"<?xml version="1.0"?><COLLADA><library_geometries><geometry id="g1" name="Tri"><mesh><source id="p"><float_array id="p-arr" count="9">0 0 0 1 0 0 0 1 0</float_array></source><triangles count="1"><input semantic="VERTEX" offset="0"/><p>0 1 2</p></triangles></mesh></geometry></library_geometries></COLLADA>"#;
        assert_eq!(import_model("t.dae", dae.as_bytes(), false).unwrap().total_triangles(), 1);

        let off = "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
        assert_eq!(import_model("t.off", off.as_bytes(), false).unwrap().total_triangles(), 1);

        let s = sample_scene();
        let usda = export_usda(&s);
        let imp_usd = import_model("cube.usda", usda.as_bytes(), true).unwrap();
        assert_eq!(imp_usd.format, "USDA");
        assert_eq!(imp_usd.total_vertices(), 8);
        assert_eq!(imp_usd.total_triangles(), 12);
    }
}
