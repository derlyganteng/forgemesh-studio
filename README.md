# ForgeMesh Studio

**ForgeMesh Studio** (`com.forgemesh.studio`) is a native **Android 3D modeling, sculpting, UV editing, retopology, bone rigging, look-dev, and film animation suite** built in **pure Rust + `wgpu 24` (Vulkan 1.1+ with automatic GLES3 fallback)** and a thin, 100% custom Android Java UI.

---

## Key Features (v3.0.0)

### Polygon Modeling & Non-Destructive Pipeline
- **10 Exact Blender Default Primitives** (unit-tested vertex/face counts): Plane (`4v/1f`), Cube (`8v/6f`), Circle (`32v`), UV Sphere (`482v/512f`), Icosphere (`42v/80f`), Cylinder (`32v/32f`), Cone (`32v/32f`), Torus (`1152v/576f`), Grid (`100v/81f`), and Suzanne Monkey (`507v/500f`).
- **Object & Edit Modes** (`Vertex` / `Edge` / `Face`): Extrude, Inset, Bevel, Loop Cut, Catmull-Clark Subdivision, Solidify, Poke, Triangulate, Smooth, Twist/Taper/Bend deforms, Flip Normals, CSG Booleans (Union / Difference / Intersect).
- **Non-Destructive Modifier Stack**: Live, toggleable, reorderable (`↑`), and bakeable (`✓` Apply) `Subsurf`, `Mirror`, `Solidify`, `Array 3x`, and `Bevel` stack evaluated in exact Blender order (`Base Mesh → Shape Keys → Modifier Stack → Armature Skinning → World Transform`).
- **Shape Keys (Morph Targets)**: Live `Inflate`, `Twist`, and `Taper` morph targets with `0.0–1.0` weight blending.
- **15-Function Blender-Parity Mobile Knife Tool**: Tap or slide-to-aim chained magenta cuts with auto vertex/edge snap, closed interior custom-shape cutting, **Cut Through (`Thru` / `Z`)**, **Midpoint (`Mid` / `Shift`)**, **X/Y/Z axis lock guide lines**, **30° angle snap (`C`/`A`)**, **New cut chain (`RMB`)**, and in-place emerald **`Cut ✓`** confirmation.

### Sculpting, UV Editing & Retopology
- **Symmetry Sculpting**: Clay, Inflate, Grab, Smooth, Flatten, and Crease brushes with live X-symmetry and remesh.
- **UV Editing (`mode_uv`)**: Smart 6-sided Box Atlas, Planar, Cylindrical, and Spherical unwraps, Rotate 90°, Flip U, Pack `[0..1]`, live **8×8 UV Checkerboard PBR preview**, and a draggable floating **2D UV Canvas (`UvEditorView`)** with pointer-safe 1-finger pan and 2-finger pinch scale.
- **Retopology Engine**: Spatial Vertex-Clustering Decimate 50%, Tris → Quads (`Alt+J`), Quad Remesh, Taubin volume-preserving Relax Edge Flow, and Merge by Distance / Weld Doubles.

### Rigging, Lighting, Look-Dev & Film Animation
- **3D Octahedral Bones & Analytical 2-Bone IK**: Depth-free octahedral bones, tap-to-place/extrude/subdivide/mirror/humanoid rig, auto-weight LBS skinning, live pose gizmos, and Law-of-Cosines **2-Bone IK Solver (`IK`)**.
- **Cook-Torrance GGX PBR + Procedural Shaders**: 6 live GPU procedural PBR shaders (`Solid`, `Checker`, `Brick`, `Marble`, `Wood`, `Carbon`) with scale & emissive glow, 4 HDRI lighting presets (`Studio`, `Sunset`, `Night`, `Clay`), up to 4 dynamic lights (`Sun`, `Point`, `Spot`, `Area`), and configurable Render passes (`720p`/`1080p`/`1024²`, Alpha PNG, Clay/Wire).
- **Desktop Animator Window**: Movable, resizable, collapsible floating window with **`Time`**, **`Graph`** (interactive cubic Bézier X/Y/Z **F-Curve Graph Editor** with playhead scrubbing), **`Presets`**, and **`Export`** (`GLB`, `FBX`, `OBJ`, `STL`, `USDA`, `PNG`) tabs plus Onion Skinning & Cam Track.

### Mobile UX & Craft
- **100% Custom Android UI**: Zero stock `AlertDialog`/`PopupMenu`/`Toast`; Apple SF-Symbols 24×24 optical keyline vector icons (`OutlineIconDrawable`).
- **Optional Android 12+ Material You Theme** (`View → Material You`, persisted), **Landscape lock** (`sensorLandscape`), **Explorer Multi-Select**, and **pointer-ID-tracked multi-touch camera controls** (zero snap on finger release).

---

## Architecture

```text
forgemesh-studio/
├── crates/
│   ├── forgemesh-core/       # Pure-Rust 3D kernel (mesh, poly_ops, knife, sculpt, rig/IK, UV, retopo, PBR shaders, IO)
│   ├── forgemesh-android/    # wgpu 24 Vulkan/GLES3 renderer, C-ABI FFI, touch/gizmo/camera controller, Gauntlet tests
│   └── forgemesh-cli/        # Headless CLI & showcase exporter
├── android/
│   ├── jni_bridge.c          # Thin C JNI bridge (43 exported JNI symbols)
│   └── app/src/main/
│       ├── AndroidManifest.xml
│       ├── res/drawable/ic_launcher.xml
│       └── java/com/forgemesh/studio/
│           ├── MainActivity.java         # Full custom Studio UI, Inspector, Animator Window, Knife HUD
│           ├── ForgeWgpuView.java        # SurfaceView + pointer-safe multi-touch camera & tool input
│           ├── UvEditorView.java         # Interactive 2D [0,1]^2 UV Canvas
│           ├── GraphEditorView.java      # Interactive X/Y/Z Bezier F-Curve Graph Editor
│           ├── TimelineScrubberView.java # Film timeline scrubber & keyframe markers
│           ├── OutlineIconDrawable.java  # 24x24 optical keyline vector icon renderer
│           └── NativeBridge.java         # JNI bindings
└── build_apk.sh              # End-to-end test, aarch64 Rust build, 16 KB alignment, javac/d8 & apksigner pipeline
```

---

## Building

### Prerequisites
- Rust toolchain with `aarch64-linux-android` target
- Android NDK (`aarch64-linux-android28-clang`, `llvm-strip`)
- Android SDK build-tools (`aapt2`, `d8`, `zipalign`, `apksigner`) & JDK 17+

### Run Tests
```bash
cargo test --workspace
```

### Build Signed 16 KB-Aligned APK (`arm64-v8a`)
```bash
./build_apk.sh
```
The script runs all Rust unit tests + Naga WGSL shader validation, compiles `libforgemesh_android.so` with 16 KB (`0x4000`) ELF page alignment, compiles & dexes the Java UI, aligns, signs (v2 + v3), and outputs the release APK.

---

## License

Released under the [MIT License](LICENSE).
