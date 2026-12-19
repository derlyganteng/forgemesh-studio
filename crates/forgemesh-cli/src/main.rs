//! ForgeMesh Studio CLI — builds a multi-mode showcase scene, exports GLB/OBJ/STL,
//! and renders a 4-view studio PNG directly from the pure-Rust engine.

use forgemesh_core::cad;
use forgemesh_core::io;
use forgemesh_core::material;
use forgemesh_core::math::{Color, Vec3};
use forgemesh_core::poly_ops;
use forgemesh_core::primitives;
use forgemesh_core::registry::{dispatch, EditorAction};
use forgemesh_core::render;
use forgemesh_core::scene::Scene;
use forgemesh_core::sculpt::{self, SculptBrush, SculptBrushKind};
use std::env;
use std::fs;
use std::path::Path;

fn build_showcase_scene() -> Scene {
    let mut scene = Scene::new();

    // 1. Low-poly + Extrude + Bevel + Catmull-Clark Subdivision hero pedestal (Center)
    let mut poly_mesh = primitives::cube(1.4);
    let top = poly_mesh.select_faces_by_normal(Vec3::Y, 0.7);
    poly_ops::extrude_faces(&mut poly_mesh, &top, 0.55);
    let top2 = poly_mesh.select_faces_by_normal(Vec3::Y, 0.7);
    poly_ops::inset_faces(&mut poly_mesh, &top2, 0.35);
    poly_ops::extrude_faces(&mut poly_mesh, &top2, 0.45);
    poly_mesh = poly_ops::subdivide_catmull_clark(&poly_mesh, 2);
    poly_ops::drop_to_floor(&mut poly_mesh);
    let id1 = scene.add_object("Poly_Subdiv_Hero", poly_mesh);
    if let Some(obj) = scene.objects.iter_mut().find(|o| o.id == id1) {
        obj.material.name = "CobaltAlloy".to_string();
        obj.material.base_color = Color::rgb(0.28, 0.56, 0.92);
        obj.material.roughness = 0.28;
        obj.material.metallic = 0.45;
        obj.transform.position = Vec3::new(-1.85, 0.0, 0.4);
    }

    // 2. Sculpted organic clay bust with X-symmetry + vertex paint (Left-Back)
    let mut sculpt_mesh = primitives::icosphere(0.95, 3);
    sculpt::apply_stroke(
        &mut sculpt_mesh,
        Vec3::new(0.45, 0.4, 0.65),
        Vec3::ZERO,
        SculptBrush { kind: SculptBrushKind::Clay, radius: 0.6, strength: 0.28, symmetry_x: true, invert: false },
    );
    sculpt::apply_stroke(
        &mut sculpt_mesh,
        Vec3::new(0.0, 0.75, 0.2),
        Vec3::new(0.0, 0.35, 0.0),
        SculptBrush { kind: SculptBrushKind::Grab, radius: 0.7, strength: 0.6, symmetry_x: false, invert: false },
    );
    material::paint_vertices(&mut sculpt_mesh, Vec3::new(0.0, 0.7, 0.5), 0.85, Color::rgb(0.98, 0.58, 0.36), 0.75);
    poly_ops::drop_to_floor(&mut sculpt_mesh);
    let id2 = scene.add_object("Sculpt_Clay_Form", sculpt_mesh);
    if let Some(obj) = scene.objects.iter_mut().find(|o| o.id == id2) {
        obj.material.name = "WarmTerracotta".to_string();
        obj.material.base_color = Color::rgb(0.86, 0.52, 0.42);
        obj.material.roughness = 0.55;
        obj.transform.position = Vec3::new(0.0, 0.0, -0.35);
    }

    // 3. Parametric CAD Spur Gear (Right)
    let mut gear = cad::parametric_gear(12, 0.95, 0.24, 0.42);
    poly_ops::rotate_euler_deg(&mut gear, Vec3::new(72.0, 0.0, 18.0));
    poly_ops::drop_to_floor(&mut gear);
    let id3 = scene.add_object("CAD_Spur_Gear", gear);
    if let Some(obj) = scene.objects.iter_mut().find(|o| o.id == id3) {
        obj.material.name = "BrushedTitanium".to_string();
        obj.material.base_color = Color::rgb(0.80, 0.83, 0.88);
        obj.material.roughness = 0.22;
        obj.material.metallic = 0.82;
        obj.transform.position = Vec3::new(1.85, 0.0, 0.35);
    }

    // 4. Voxel / Roblox-style Studded Model (Front Center)
    let _ = dispatch(&mut scene, EditorAction::VoxelAdd { x: 0, y: 0, z: 0, color: Color::rgb(0.92, 0.26, 0.28), stud: true });
    let _ = dispatch(&mut scene, EditorAction::VoxelAdd { x: 1, y: 0, z: 0, color: Color::rgb(0.92, 0.26, 0.28), stud: true });
    let _ = dispatch(&mut scene, EditorAction::VoxelAdd { x: 2, y: 0, z: 0, color: Color::rgb(0.95, 0.76, 0.20), stud: true });
    let _ = dispatch(&mut scene, EditorAction::VoxelAdd { x: 1, y: 1, z: 0, color: Color::rgb(0.24, 0.78, 0.54), stud: true });
    let _ = dispatch(&mut scene, EditorAction::VoxelRebuildMesh);
    if let Some(obj) = scene.selected_mut() {
        obj.name = "Voxel_Stud_Block".to_string();
        obj.material.base_color = Color::WHITE;
        obj.material.roughness = 0.35;
        obj.transform.position = Vec3::new(-0.55, 0.0, 1.55);
    }

    // 5. Auto-Rigged Cylinder test on first object
    scene.selected_id = Some(id2);
    let _ = dispatch(&mut scene, EditorAction::AddAutoRig);

    scene
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let out_dir = args.get(1).map(|s| s.as_str()).unwrap_or("out");
    fs::create_dir_all(out_dir).expect("Failed to create output directory");

    let scene = build_showcase_scene();
    println!(
        "ForgeMesh Studio CLI: {} objects, {} triangles",
        scene.objects.len(),
        scene.total_triangles()
    );

    let glb_path = Path::new(out_dir).join("forgemesh_showcase.glb");
    fs::write(&glb_path, io::export_glb(&scene)).expect("Failed to write GLB");

    let obj_path = Path::new(out_dir).join("forgemesh_showcase.obj");
    fs::write(&obj_path, io::export_obj(&scene, Some("forgemesh_showcase.mtl"))).expect("Failed to write OBJ");

    let mtl_path = Path::new(out_dir).join("forgemesh_showcase.mtl");
    fs::write(&mtl_path, io::export_mtl(&scene)).expect("Failed to write MTL");

    let stl_path = Path::new(out_dir).join("forgemesh_showcase.stl");
    fs::write(&stl_path, io::export_stl_binary(&scene)).expect("Failed to write STL");

    let quad = render::render_quad_view(&scene, 480, 360);
    let png_path = Path::new(out_dir).join("forgemesh_showcase_4view.png");
    fs::write(&png_path, render::encode_png(&quad)).expect("Failed to write PNG");

    println!("Exported GLB, OBJ, MTL, STL, and 4-view PNG to {}", out_dir);
}
