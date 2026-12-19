# AGENT.md — Engineering Rules & Architecture Guide for ForgeMesh Studio

This file defines the engineering contract, architecture invariants, and build/test workflow for AI agents and human contributors working on **ForgeMesh Studio** (`com.forgemesh.studio`).

---

## 1. Core Architecture Invariants

1. **Pure-Rust 3D Kernel (`crates/forgemesh-core`)**:
   - All geometry, topology (`poly_ops`), Knife cutting, UV unwrapping, retopology, sculpting, rigging/IK, procedural PBR shaders, modifier stacks, shape keys, animation tracks, and file IO (`GLB`, `FBX`, `OBJ`, `STL`, `USDA`, `PNG`) live in `forgemesh-core` with zero Android dependencies.
   - **Evaluation Order (Blender-exact)**:
     `Base Mesh (self.mesh)` → `Shape Keys (morph deltas)` → `Enabled Modifier Stack` → `Armature LBS Skinning` → `World TRS Transform`.
   - **10 Exact Blender Default Primitives** (protected by unit test `exact_blender_default_primitive_counts`):
     Plane `4v/1f`, Cube `8v/6f`, Circle `32v`, UV Sphere `482v/512f`, Icosphere `42v/80f`, Cylinder `32v/32f`, Cone `32v/32f`, Torus `1152v/576f`, Grid `100v/81f`, Suzanne Monkey `507v/500f`. Never alter these vertex/face counts.

2. **GPU Renderer & C-ABI Bridge (`crates/forgemesh-android` + `android/jni_bridge.c`)**:
   - Uses **`wgpu 24`** (Vulkan 1.1+ with automatic GLES3 fallback) with Naga-validated WGSL PBR and overlay line shaders (`validate_wgsl_pbr_and_line_shaders`).
   - Prefer routing new Inspector/HUD actions through `forgemesh_dispatch_action` and structured JSON state in `forgemesh_scene_hierarchy_json` rather than proliferating unnecessary JNI functions.
   - Whenever a new JNI function is added, update all 3 layers atomically: `crates/forgemesh-android/src/lib.rs`, `android/jni_bridge.c`, and `NativeBridge.java`.

3. **100% Custom Android UI (`android/app/src/main/java/com/forgemesh/studio/`)**:
   - **Zero stock Android dialogs/popups/toasts**: Never use `AlertDialog`, `PopupMenu`, or `Toast`. Use `showCustomMenu`, `showCustomInputModal`, and `showStudioToast`.
   - **Optical 24×24 Icons**: Add all new UI icons to `OutlineIconDrawable.java` using the calibrated `24×24` grid (`1.78f` primary stroke, `1.55f` subtle stroke).
   - **Material You Theme Tokens**: Style every floating panel, pill, and accent element via `cSurface(...)`, `cPanelBg(...)`, `cBorder()`, `cAccent()`, `cPillActiveBg()`, and `cPillActiveFg()`, and refresh it inside `applyThemeLive()`.
   - **Pointer-Safe Multi-Touch**: All custom touch views (`ForgeWgpuView`, `UvEditorView`) MUST track `activePointerId`, handle `ACTION_POINTER_UP` re-anchoring, and guard post-pinch single-finger drift so the camera or UVs never snap on finger release.
   - **Orientation**: Keep `android:screenOrientation="sensorLandscape"` in `AndroidManifest.xml`.

---

## 2. Signing & Packaging Rules

- **Never commit private keystores** (`signing/*.jks`, `*.keystore`) or build artifacts (`target/`, `apk_build/`) to Git.
- Always maintain **16 KB (`0x4000`) ELF LOAD page alignment** on `libforgemesh_android.so` for Android 15+ compatibility.
- Bump both `android:versionCode` and `android:versionName` in `AndroidManifest.xml` (and the output tag in `build_apk.sh`) on every release.

---

## 3. Mandatory Verification Loop (Gauntlet)

Before committing or shipping any change, run the full build & verification pipeline:

```bash
cargo test --workspace
./build_apk.sh
```

A change is **only complete** when:
1. All Rust unit tests in `forgemesh-core` and `forgemesh-android` (including Naga WGSL validation and `gauntlet_full_studio_end_to_end`) pass with `0 failed`.
2. `aarch64-linux-android` release `libforgemesh_android.so` verifies `0x4000` alignment on every `LOAD` segment.
3. `aapt2`, `javac`, `d8`, `zipalign`, and `apksigner verify` (v2 + v3) all succeed cleanly.
