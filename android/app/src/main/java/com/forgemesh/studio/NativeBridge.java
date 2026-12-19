package com.forgemesh.studio;

import android.view.Surface;

public final class NativeBridge {
    static {
        System.loadLibrary("forgemesh_android");
    }

    public static native int initEngine();
    public static native void orbitCamera(float dx, float dy, float zoom);
    public static native void panCamera(float dx, float dy);
    public static native int tick(float dtSec);
    public static native int setFrame(float frame);
    public static native String getTimelineJson();
    public static native int viewportTouch(int phase, float ndcX, float ndcY, float dxPx, float dyPx, float aspect);
    public static native float[] getCameraVP(float aspect);
    public static native float[] getCameraEye();
    public static native String getSceneHierarchyJson();
    public static native int selectObject(long id);
    public static native int toggleSelectObject(long id);
    public static native int selectAllObjects();
    public static native int clearSelection();
    public static native String getLightingJson();
    public static native int toggleLightEnabled(long id);
    public static native int cycleLightColor(long id);
    public static native int stepLightIntensity(long id, float delta);
    public static native String getRigJson();
    public static native int selectBone(int idx);
    public static native int setBonePose(int idx, float rx, float ry, float rz);
    public static native int setBoneTail(int idx, float tx, float ty, float tz);
    public static native float[] getUvWireframeBuffer();
    public static native int transformUv(float du, float dv, float rotDeg, float scale);
    public static native int toggleVisibility(long id);
    public static native int renameObject(long id, String name);
    public static native int setTransform(long id, float px, float py, float pz, float rx, float ry, float rz, float sx, float sy, float sz);
    public static native int setMaterial(long id, float r, float g, float b, float metallic, float roughness);
    public static native String dispatchAction(String actionId);
    public static native String execJson(String cmdJson);
    public static native String importObj(byte[] objBytes);
    public static native String importModel(String filename, byte[] modelBytes, boolean autoFit);
    public static native float[] getVertexBuffer();
    public static native float[] getWireframeBuffer();
    public static native float[] getSelectionOverlayBuffer();
    public static native float[] getEditPointsBuffer();
    public static native float[] getGizmoBuffer();
    public static native byte[] getLastExportBytes();
    public static native String getDockToolsJson();

    // Pure-Rust wgpu (Vulkan + GLES fallback) Renderer Bridge
    public static native int wgpuSurfaceCreate(Surface surface, int width, int height);
    public static native void wgpuSurfaceResize(int width, int height);
    public static native void wgpuSurfaceDestroy();
    public static native int wgpuRenderFrame(float dtSec);
    public static native void wgpuSetWireframe(boolean enabled);
    public static native String wgpuBackendInfo();
}
