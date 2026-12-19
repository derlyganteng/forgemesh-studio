#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <android/native_window_jni.h>

extern int32_t forgemesh_init(void);
extern void forgemesh_orbit(float dx_deg, float dy_deg, float zoom_delta);
extern void forgemesh_pan(float dx, float dy);
extern int32_t forgemesh_tick(float dt_sec);
extern int32_t forgemesh_set_frame(float frame);
extern char* forgemesh_timeline_json(void);
extern int32_t forgemesh_viewport_touch(int32_t phase, float ndc_x, float ndc_y, float dx_px, float dy_px, float aspect);
extern void forgemesh_get_camera_vp(float aspect, float* out_mat16);
extern void forgemesh_get_camera_eye(float* out_xyz3);
extern char* forgemesh_scene_hierarchy_json(void);
extern int32_t forgemesh_select_object(uint64_t id);
extern int32_t forgemesh_toggle_select_object(uint64_t id);
extern int32_t forgemesh_select_all_objects(void);
extern int32_t forgemesh_clear_selection(void);
extern char* forgemesh_lighting_json(void);
extern int32_t forgemesh_toggle_light(uint64_t id);
extern int32_t forgemesh_cycle_light_color(uint64_t id);
extern int32_t forgemesh_step_light_intensity(uint64_t id, float delta);
extern char* forgemesh_rig_json(void);
extern int32_t forgemesh_select_bone(int32_t idx);
extern int32_t forgemesh_set_bone_pose(int32_t idx, float rx, float ry, float rz);
extern int32_t forgemesh_set_bone_tail(int32_t idx, float tx, float ty, float tz);
extern size_t forgemesh_copy_uv_wireframe(float* dst, size_t cap);
extern int32_t forgemesh_transform_uv(float du, float dv, float rot_deg, float scale);
extern int32_t forgemesh_toggle_visibility(uint64_t id);
extern int32_t forgemesh_rename_object(uint64_t id, const char* name);
extern int32_t forgemesh_set_transform(uint64_t id, float px, float py, float pz, float rx, float ry, float rz, float sx, float sy, float sz);
extern int32_t forgemesh_set_material(uint64_t id, float r, float g, float b, float metallic, float roughness);
extern char* forgemesh_dispatch_action(const char* action_id);
extern char* forgemesh_exec_json(const char* cmd_json);
extern char* forgemesh_import_obj(const uint8_t* data, size_t len);
extern char* forgemesh_import_model(const char* filename, const uint8_t* data, size_t len, int32_t auto_fit);
extern size_t forgemesh_copy_vertices(float* dst, size_t cap);
extern size_t forgemesh_copy_wireframe(float* dst, size_t cap);
extern size_t forgemesh_copy_sel_overlay(float* dst, size_t cap);
extern size_t forgemesh_copy_edit_points(float* dst, size_t cap);
extern size_t forgemesh_copy_gizmo(float* dst, size_t cap);
extern size_t forgemesh_copy_export(uint8_t* dst, size_t cap);
extern char* forgemesh_dock_tools_json(void);
extern void forgemesh_free_string(char* ptr);

extern int32_t forgemesh_wgpu_surface_create(void* native_window, int32_t width, int32_t height);
extern void forgemesh_wgpu_surface_resize(int32_t width, int32_t height);
extern void forgemesh_wgpu_surface_destroy(void);
extern int32_t forgemesh_wgpu_render_frame(float dt_sec);
extern void forgemesh_wgpu_set_wireframe(int32_t enabled);
extern char* forgemesh_wgpu_backend_info(void);

static jfloatArray copy_f32_buf(JNIEnv* env, size_t (*fn)(float*, size_t)) {
    size_t len = fn(NULL, 0);
    jfloatArray arr = (*env)->NewFloatArray(env, (jsize)len);
    if (arr && len > 0) {
        float* tmp = (float*)malloc(len * sizeof(float));
        if (tmp) {
            fn(tmp, len);
            (*env)->SetFloatArrayRegion(env, arr, 0, (jsize)len, tmp);
            free(tmp);
        }
    }
    return arr;
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_initEngine(JNIEnv* e, jclass c) { (void)e;(void)c; return forgemesh_init(); }
JNIEXPORT void JNICALL Java_com_forgemesh_studio_NativeBridge_orbitCamera(JNIEnv* e, jclass c, jfloat dx, jfloat dy, jfloat z) { (void)e;(void)c; forgemesh_orbit(dx, dy, z); }
JNIEXPORT void JNICALL Java_com_forgemesh_studio_NativeBridge_panCamera(JNIEnv* e, jclass c, jfloat dx, jfloat dy) { (void)e;(void)c; forgemesh_pan(dx, dy); }
JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_tick(JNIEnv* e, jclass c, jfloat dt) { (void)e;(void)c; return forgemesh_tick(dt); }
JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_setFrame(JNIEnv* e, jclass c, jfloat frame) { (void)e;(void)c; return forgemesh_set_frame(frame); }

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_getTimelineJson(JNIEnv* env, jclass c) {
    (void)c;
    char* res = forgemesh_timeline_json();
    jstring out = (*env)->NewStringUTF(env, res ? res : "{}");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_viewportTouch(JNIEnv* e, jclass c, jint ph, jfloat nx, jfloat ny, jfloat dx, jfloat dy, jfloat asp) {
    (void)e;(void)c; return forgemesh_viewport_touch(ph, nx, ny, dx, dy, asp);
}

JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getCameraVP(JNIEnv* env, jclass c, jfloat aspect) {
    (void)c;
    float m[16];
    forgemesh_get_camera_vp(aspect, m);
    jfloatArray arr = (*env)->NewFloatArray(env, 16);
    if (arr) (*env)->SetFloatArrayRegion(env, arr, 0, 16, m);
    return arr;
}

JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getCameraEye(JNIEnv* env, jclass c) {
    (void)c;
    float p[3];
    forgemesh_get_camera_eye(p);
    jfloatArray arr = (*env)->NewFloatArray(env, 3);
    if (arr) (*env)->SetFloatArrayRegion(env, arr, 0, 3, p);
    return arr;
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_getSceneHierarchyJson(JNIEnv* env, jclass c) {
    (void)c;
    char* res = forgemesh_scene_hierarchy_json();
    jstring out = (*env)->NewStringUTF(env, res ? res : "{}");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_selectObject(JNIEnv* e, jclass c, jlong id) {
    (void)e;(void)c; return forgemesh_select_object((uint64_t)id);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_toggleSelectObject(JNIEnv* e, jclass c, jlong id) {
    (void)e;(void)c; return forgemesh_toggle_select_object((uint64_t)id);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_selectAllObjects(JNIEnv* e, jclass c) {
    (void)e;(void)c; return forgemesh_select_all_objects();
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_clearSelection(JNIEnv* e, jclass c) {
    (void)e;(void)c; return forgemesh_clear_selection();
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_getLightingJson(JNIEnv* env, jclass c) {
    (void)c;
    char* res = forgemesh_lighting_json();
    jstring out = (*env)->NewStringUTF(env, res ? res : "{}");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_toggleLightEnabled(JNIEnv* e, jclass c, jlong id) {
    (void)e;(void)c; return forgemesh_toggle_light((uint64_t)id);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_cycleLightColor(JNIEnv* e, jclass c, jlong id) {
    (void)e;(void)c; return forgemesh_cycle_light_color((uint64_t)id);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_stepLightIntensity(JNIEnv* e, jclass c, jlong id, jfloat delta) {
    (void)e;(void)c; return forgemesh_step_light_intensity((uint64_t)id, delta);
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_getRigJson(JNIEnv* env, jclass c) {
    (void)c;
    char* res = forgemesh_rig_json();
    jstring out = (*env)->NewStringUTF(env, res ? res : "{}");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_selectBone(JNIEnv* e, jclass c, jint idx) {
    (void)e;(void)c; return forgemesh_select_bone(idx);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_setBonePose(JNIEnv* e, jclass c, jint idx, jfloat rx, jfloat ry, jfloat rz) {
    (void)e;(void)c; return forgemesh_set_bone_pose(idx, rx, ry, rz);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_setBoneTail(JNIEnv* e, jclass c, jint idx, jfloat tx, jfloat ty, jfloat tz) {
    (void)e;(void)c; return forgemesh_set_bone_tail(idx, tx, ty, tz);
}

JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getUvWireframeBuffer(JNIEnv* env, jclass c) {
    (void)c; return copy_f32_buf(env, forgemesh_copy_uv_wireframe);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_transformUv(JNIEnv* e, jclass c, jfloat du, jfloat dv, jfloat rot, jfloat scale) {
    (void)e;(void)c; return forgemesh_transform_uv(du, dv, rot, scale);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_toggleVisibility(JNIEnv* e, jclass c, jlong id) {
    (void)e;(void)c; return forgemesh_toggle_visibility((uint64_t)id);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_renameObject(JNIEnv* env, jclass c, jlong id, jstring name) {
    (void)c;
    const char* cname = (*env)->GetStringUTFChars(env, name, NULL);
    int32_t ok = forgemesh_rename_object((uint64_t)id, cname);
    (*env)->ReleaseStringUTFChars(env, name, cname);
    return ok;
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_setTransform(
    JNIEnv* e, jclass c, jlong id, jfloat px, jfloat py, jfloat pz, jfloat rx, jfloat ry, jfloat rz, jfloat sx, jfloat sy, jfloat sz
) {
    (void)e;(void)c;
    return forgemesh_set_transform((uint64_t)id, px, py, pz, rx, ry, rz, sx, sy, sz);
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_setMaterial(
    JNIEnv* e, jclass c, jlong id, jfloat r, jfloat g, jfloat b, jfloat met, jfloat rough
) {
    (void)e;(void)c;
    return forgemesh_set_material((uint64_t)id, r, g, b, met, rough);
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_dispatchAction(JNIEnv* env, jclass c, jstring actionId) {
    (void)c;
    const char* cid = (*env)->GetStringUTFChars(env, actionId, NULL);
    char* res = forgemesh_dispatch_action(cid);
    (*env)->ReleaseStringUTFChars(env, actionId, cid);
    jstring out = (*env)->NewStringUTF(env, res ? res : "");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_execJson(JNIEnv* env, jclass c, jstring cmdJson) {
    (void)c;
    const char* raw = cmdJson ? (*env)->GetStringUTFChars(env, cmdJson, NULL) : "{}";
    char* res = forgemesh_exec_json(raw);
    if (cmdJson) (*env)->ReleaseStringUTFChars(env, cmdJson, raw);
    jstring out = (*env)->NewStringUTF(env, res ? res : "{\"ok\":false}");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_importModel(JNIEnv* env, jclass c, jstring filename, jbyteArray data, jboolean autoFit) {
    (void)c;
    const char* fn = filename ? (*env)->GetStringUTFChars(env, filename, NULL) : "model.obj";
    jsize len = (*env)->GetArrayLength(env, data);
    jbyte* ptr = (*env)->GetByteArrayElements(env, data, NULL);
    char* res = forgemesh_import_model(fn, (const uint8_t*)ptr, (size_t)len, autoFit ? 1 : 0);
    (*env)->ReleaseByteArrayElements(env, data, ptr, JNI_ABORT);
    if (filename) (*env)->ReleaseStringUTFChars(env, filename, fn);
    jstring out = (*env)->NewStringUTF(env, res ? res : "");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_importObj(JNIEnv* env, jclass c, jbyteArray data) {
    (void)c;
    jsize len = (*env)->GetArrayLength(env, data);
    jbyte* ptr = (*env)->GetByteArrayElements(env, data, NULL);
    char* res = forgemesh_import_obj((const uint8_t*)ptr, (size_t)len);
    (*env)->ReleaseByteArrayElements(env, data, ptr, JNI_ABORT);
    jstring out = (*env)->NewStringUTF(env, res ? res : "");
    forgemesh_free_string(res);
    return out;
}

JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getVertexBuffer(JNIEnv* env, jclass c) { (void)c; return copy_f32_buf(env, forgemesh_copy_vertices); }
JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getWireframeBuffer(JNIEnv* env, jclass c) { (void)c; return copy_f32_buf(env, forgemesh_copy_wireframe); }
JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getSelectionOverlayBuffer(JNIEnv* env, jclass c) { (void)c; return copy_f32_buf(env, forgemesh_copy_sel_overlay); }
JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getEditPointsBuffer(JNIEnv* env, jclass c) { (void)c; return copy_f32_buf(env, forgemesh_copy_edit_points); }
JNIEXPORT jfloatArray JNICALL Java_com_forgemesh_studio_NativeBridge_getGizmoBuffer(JNIEnv* env, jclass c) { (void)c; return copy_f32_buf(env, forgemesh_copy_gizmo); }

JNIEXPORT jbyteArray JNICALL Java_com_forgemesh_studio_NativeBridge_getLastExportBytes(JNIEnv* env, jclass c) {
    (void)c;
    size_t len = forgemesh_copy_export(NULL, 0);
    jbyteArray arr = (*env)->NewByteArray(env, (jsize)len);
    if (arr && len > 0) {
        uint8_t* tmp = (uint8_t*)malloc(len);
        if (tmp) {
            forgemesh_copy_export(tmp, len);
            (*env)->SetByteArrayRegion(env, arr, 0, (jsize)len, (const jbyte*)tmp);
            free(tmp);
        }
    }
    return arr;
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_getDockToolsJson(JNIEnv* env, jclass c) {
    (void)c;
    char* res = forgemesh_dock_tools_json();
    jstring out = (*env)->NewStringUTF(env, res ? res : "[]");
    forgemesh_free_string(res);
    return out;
}

// ==================== WGPU NATIVE SURFACE JNI BRIDGES ====================

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_wgpuSurfaceCreate(JNIEnv* env, jclass c, jobject surface, jint width, jint height) {
    (void)c;
    if (!surface) return 0;
    ANativeWindow* win = ANativeWindow_fromSurface(env, surface);
    if (!win) return 0;
    return forgemesh_wgpu_surface_create((void*)win, width, height);
}

JNIEXPORT void JNICALL Java_com_forgemesh_studio_NativeBridge_wgpuSurfaceResize(JNIEnv* e, jclass c, jint width, jint height) {
    (void)e; (void)c;
    forgemesh_wgpu_surface_resize(width, height);
}

JNIEXPORT void JNICALL Java_com_forgemesh_studio_NativeBridge_wgpuSurfaceDestroy(JNIEnv* e, jclass c) {
    (void)e; (void)c;
    forgemesh_wgpu_surface_destroy();
}

JNIEXPORT jint JNICALL Java_com_forgemesh_studio_NativeBridge_wgpuRenderFrame(JNIEnv* e, jclass c, jfloat dt) {
    (void)e; (void)c;
    return forgemesh_wgpu_render_frame(dt);
}

JNIEXPORT void JNICALL Java_com_forgemesh_studio_NativeBridge_wgpuSetWireframe(JNIEnv* e, jclass c, jboolean enabled) {
    (void)e; (void)c;
    forgemesh_wgpu_set_wireframe(enabled ? 1 : 0);
}

JNIEXPORT jstring JNICALL Java_com_forgemesh_studio_NativeBridge_wgpuBackendInfo(JNIEnv* env, jclass c) {
    (void)c;
    char* res = forgemesh_wgpu_backend_info();
    jstring out = (*env)->NewStringUTF(env, res ? res : "wgpu");
    forgemesh_free_string(res);
    return out;
}
