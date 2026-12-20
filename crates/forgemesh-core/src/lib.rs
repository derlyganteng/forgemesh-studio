//! ForgeMesh Studio Core — Zero-Dependency Pure-Rust 3D Modeling Engine.

pub mod anim;
pub mod cad;
pub mod io;
pub mod io_import;
pub mod material;
pub mod math;
pub mod mesh;
pub mod physics;
pub mod vfx;
pub mod poly_ops;
pub mod primitives;
pub mod project;
pub mod registry;
pub mod render;
pub mod rig;
pub mod scene;
pub mod sculpt;
pub mod voxel;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad::BooleanOp;
    use crate::math::{Color, Vec2, Vec3};
    use crate::registry::{dispatch, EditorAction};
    use crate::scene::{EditMode, Scene};
    use crate::sculpt::SculptBrushKind;

    #[test]
    fn test_v3_modifier_stack_shapekeys_shaders_and_ik() {
        let mut obj = scene::SceneObject::new(1, "Hero", primitives::cube(2.0));
        // 1. Non-destructive Modifier Stack (Mirror + Subsurf)
        obj.modifiers.push(scene::ModifierEntry { kind: scene::ModifierKind::Mirror(0), enabled: true });
        obj.modifiers.push(scene::ModifierEntry { kind: scene::ModifierKind::Subsurf(1), enabled: true });
        let eval_on = obj.evaluated_mesh();
        assert!(eval_on.faces.len() > 24, "Live Mirror + Subsurf should multiply faces non-destructively");
        assert_eq!(obj.mesh.faces.len(), 6, "Base cube cage must remain untouched (6 faces)");
        obj.modifiers[1].enabled = false;
        let eval_toggle = obj.evaluated_mesh();
        assert!(eval_toggle.faces.len() < eval_on.faces.len(), "Disabling Subsurf should immediately revert evaluated mesh");

        // 2. Shape Keys (Morph Targets)
        let deltas: Vec<Vec3> = obj.mesh.vertices.iter().map(|v| v.normalize() * 0.5).collect();
        obj.shape_keys.push(scene::ShapeKey { name: "Inflate".into(), deltas, weight: 1.0 });
        obj.modifiers.clear();
        let morphed = obj.evaluated_mesh();
        assert!(morphed.vertices[0].length() > obj.mesh.vertices[0].length() + 0.3);

        // 3. Procedural PBR Shaders
        let mut sh = material::ProceduralShader::Solid;
        for _ in 0..6 {
            let (col, r, m) = sh.sample(Vec3::new(0.4, 0.7, 0.2), Vec2::new(0.3, 0.6), 4.0, Color::WHITE, 0.4, 0.1);
            assert!(col.r >= 0.0 && r >= 0.05 && m >= 0.0);
            sh = sh.next();
        }

        // 4. Analytical 2-Bone IK Solver
        let mut skel = rig::Skeleton::new();
        let b0 = skel.add_bone("UpperArm", None, Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0));
        let b1 = skel.add_bone("ForeArm", Some(b0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 2.0, 0.0));
        assert!(skel.solve_2bone_ik(b1, Vec3::new(0.9, 1.1, 0.6)));
        assert!(skel.has_active_pose());
    }

    #[test]
    fn test_knife_closed_custom_shape_inside_face() {
        let cube = primitives::cube(2.0);
        // Closed triangle strictly inside the +Z face (z = 1.0)
        let tri_loop = vec![
            Vec3::new(0.0, 0.4, 1.0),
            Vec3::new(-0.4, -0.3, 1.0),
            Vec3::new(0.4, -0.3, 1.0),
            Vec3::new(0.0, 0.4, 1.0),
        ];
        let cut = poly_ops::knife_cut_mesh(&cube, &[(tri_loop, Vec3::new(0.0, 0.0, -1.0))], false);
        assert_eq!(cut.vertices.len(), cube.vertices.len() + 3, "Expected 3 new inner vertices");
        assert!(cut.faces.len() >= cube.faces.len() + 7, "Expected inner triangle + collar faces");
    }

    #[test]
    fn test_knife_cut_multi_stroke_splits_cleanly() {
        let cube = primitives::cube(2.0);
        assert_eq!(cube.faces.len(), 6);
        let strokes = vec![
            (vec![Vec3::new(-1.2, 0.0, 1.0), Vec3::new(1.2, 0.0, 1.0)], Vec3::new(0.0, 0.0, -1.0)),
            (vec![Vec3::new(0.0, -1.2, 1.0), Vec3::new(0.0, 1.2, 1.0)], Vec3::new(0.0, 0.0, -1.0)),
        ];
        let cut = poly_ops::knife_cut_mesh(&cube, &strokes, false);
        let cut_thru = poly_ops::knife_cut_mesh(&cube, &strokes, true);
        assert!(cut_thru.faces.len() >= cut.faces.len(), "Cut Through should slice at least as many faces as surface cut");
        assert!(cut.faces.len() > cube.faces.len(), "Expected knife cut to increase face count");
        assert!(cut.vertices.len() > cube.vertices.len(), "Expected knife cut to add split vertices");
    }

    #[test]
    fn test_poly_modeling_and_undo_redo() {
        let mut scene = Scene::new();
        dispatch(&mut scene, EditorAction::AddCube).unwrap();
        let start_faces = scene.selected().unwrap().mesh.faces.len();
        assert_eq!(start_faces, 6);

        dispatch(&mut scene, EditorAction::ExtrudeTop(0.7)).unwrap();
        assert!(scene.selected().unwrap().mesh.faces.len() > start_faces);

        dispatch(&mut scene, EditorAction::Subdivide(1)).unwrap();
        let subdiv_faces = scene.selected().unwrap().mesh.faces.len();
        assert!(subdiv_faces >= 40);

        dispatch(&mut scene, EditorAction::Undo).unwrap();
        assert!(scene.selected().unwrap().mesh.faces.len() < subdiv_faces);
        dispatch(&mut scene, EditorAction::Redo).unwrap();
        assert_eq!(scene.selected().unwrap().mesh.faces.len(), subdiv_faces);
    }

    #[test]
    fn test_sculpt_brushes_with_symmetry() {
        let mut scene = Scene::new();
        dispatch(&mut scene, EditorAction::AddSphere).unwrap();
        let before = scene.selected().unwrap().mesh.vertices.clone();
        dispatch(
            &mut scene,
            EditorAction::SculptDab {
                kind: SculptBrushKind::Clay,
                center: Vec3::new(0.45, 0.35, 0.65),
                delta: Vec3::ZERO,
                radius: 0.55,
                strength: 0.25,
                sym_x: true,
            },
        )
        .unwrap();
        assert_ne!(before, scene.selected().unwrap().mesh.vertices);
    }

    #[test]
    fn test_cad_gear_tube_and_csg_boolean() {
        let mut scene = Scene::new();
        dispatch(&mut scene, EditorAction::AddCadGear { teeth: 10, pitch_r: 1.0, thickness: 0.4 }).unwrap();
        dispatch(&mut scene, EditorAction::AddCadTube { outer_r: 0.5, inner_r: 0.25, height: 1.0 }).unwrap();
        dispatch(&mut scene, EditorAction::BooleanSelectedWithLast(BooleanOp::Subtract)).unwrap();
        assert_eq!(scene.objects.len(), 3);
        assert!(scene.selected().unwrap().mesh.faces.len() > 20);
    }

    #[test]
    fn test_voxel_stud_grid_and_uv_paint() {
        let mut scene = Scene::new();
        dispatch(&mut scene, EditorAction::VoxelAdd { x: 0, y: 0, z: 0, color: Color::rgb(0.9, 0.2, 0.2), stud: true }).unwrap();
        dispatch(&mut scene, EditorAction::VoxelAdd { x: 1, y: 0, z: 0, color: Color::rgb(0.2, 0.7, 0.9), stud: true }).unwrap();
        dispatch(&mut scene, EditorAction::VoxelRebuildMesh).unwrap();
        let obj = scene.selected_mut().unwrap();
        assert!(obj.mesh.faces.len() > 10);
        obj.texture.paint_uv_circle(Vec2::new(0.5, 0.5), 0.2, Color::rgb(1.0, 0.8, 0.1), 1.0);
        let sample = obj.texture.sample(Vec2::new(0.5, 0.5));
        assert!(sample.r > 0.9 && sample.b < 0.2);
    }

    #[test]
    fn test_rigging_skinning_and_animation() {
        let mut scene = Scene::new();
        dispatch(&mut scene, EditorAction::AddCylinder).unwrap();
        dispatch(&mut scene, EditorAction::AddAutoRig).unwrap();
        dispatch(&mut scene, EditorAction::SetPoseKeyframe { time_sec: 0.0, bone_idx: 1, rot_deg: Vec3::ZERO }).unwrap();
        dispatch(&mut scene, EditorAction::SetPoseKeyframe { time_sec: 1.0, bone_idx: 1, rot_deg: Vec3::new(0.0, 0.0, 35.0) }).unwrap();
        let obj = scene.selected().unwrap();
        let rest = obj.world_mesh(Some(0.0));
        let bent = obj.world_mesh(Some(1.0));
        assert_ne!(rest.vertices, bent.vertices);
    }

    #[test]
    fn test_glb_obj_stl_and_png_render() {
        let mut scene = Scene::new();
        dispatch(&mut scene, EditorAction::AddStudBrick { sx: 2, sz: 2 }).unwrap();
        let glb = io::export_glb(&scene);
        assert_eq!(&glb[0..4], b"glTF");
        let stl = io::export_stl_binary(&scene);
        assert!(stl.len() > 84);
        let obj_str = io::export_obj(&scene, Some("model.mtl"));
        let imported = io::import_obj(&obj_str).unwrap();
        assert!(!imported.vertices.is_empty());

        let quad = render::render_quad_view(&scene, 120, 90);
        let png = render::encode_png(&quad);
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert!(registry::dock_tools_for_mode(EditMode::Poly).len() >= 6);
    }
}
