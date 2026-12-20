package com.forgemesh.studio;

import android.content.Context;
import android.view.Choreographer;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;

/**
 * ForgeMesh Studio v2.0.0 — Pure-Rust `wgpu` (Vulkan 1.1+ / GLES3 fallback) SurfaceView Viewport.
 * Drives Cook-Torrance GGX PBR, Procedural Studio IBL, Ground Contact AO, and ACES Filmic tone mapping
 * directly on Android's native Surface via Choreographer vsync frames.
 */
public class ForgeWgpuView extends SurfaceView implements SurfaceHolder.Callback, Choreographer.FrameCallback {
    private boolean surfaceReady = false;
    private boolean running = false;
    private boolean wireOverlay = false;
    private long lastFrameNanos = 0L;
    private float prevX, prevY, downX, downY, maxMoveDist = 0f, prevPinchDist = -1f, prevMidX, prevMidY;
    private int activePointerId = MotionEvent.INVALID_POINTER_ID;
    private boolean wasMultiTouch = false;
    private boolean toolCapturedTouch = false;
    private float orbitSensitivity = 1.0f;
    private boolean invertOrbitY = false;

    public void setOrbitSensitivity(float s) { this.orbitSensitivity = Math.max(0.3f, Math.min(3.0f, s)); }
    public void setInvertOrbitY(boolean inv) { this.invertOrbitY = inv; }
    private Runnable onSceneChanged;

    public ForgeWgpuView(Context context) {
        super(context);
        getHolder().addCallback(this);
    }

    public void setOnSceneChangedListener(Runnable listener) {
        this.onSceneChanged = listener;
    }

    public void reloadMesh() {
        // Pure-Rust wgpu renderer auto-detects scene_generation changes on next vsync frame!
    }

    public void toggleWireframe() {
        wireOverlay = !wireOverlay;
        NativeBridge.wgpuSetWireframe(wireOverlay);
    }

    public void setShadingMode(int mode) {
        // Handled natively in Rust AppState via dispatchAction("shade_mode_*")
    }

    public void onResume() {
        running = true;
        lastFrameNanos = 0L;
        if (surfaceReady) {
            Choreographer.getInstance().removeFrameCallback(this);
            Choreographer.getInstance().postFrameCallback(this);
        }
    }

    public void onPause() {
        running = false;
        Choreographer.getInstance().removeFrameCallback(this);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        int w = Math.max(1, getWidth());
        int h = Math.max(1, getHeight());
        int ok = NativeBridge.wgpuSurfaceCreate(holder.getSurface(), w, h);
        surfaceReady = (ok != 0);
        if (surfaceReady) {
            NativeBridge.wgpuSetWireframe(wireOverlay);
            running = true;
            lastFrameNanos = 0L;
            Choreographer.getInstance().removeFrameCallback(this);
            Choreographer.getInstance().postFrameCallback(this);
        }
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        if (surfaceReady && width > 0 && height > 0) {
            NativeBridge.wgpuSurfaceResize(width, height);
        }
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        running = false;
        surfaceReady = false;
        Choreographer.getInstance().removeFrameCallback(this);
        NativeBridge.wgpuSurfaceDestroy();
    }

    @Override
    public void doFrame(long frameTimeNanos) {
        if (!running || !surfaceReady) return;
        float dt = (lastFrameNanos == 0L)
            ? 0.016f
            : Math.min(0.05f, Math.max(0.001f, (frameTimeNanos - lastFrameNanos) * 1e-9f));
        lastFrameNanos = frameTimeNanos;
        NativeBridge.wgpuRenderFrame(dt);
        Choreographer.getInstance().postFrameCallback(this);
    }

    private void notifySceneChanged() {
        if (onSceneChanged != null) post(onSceneChanged);
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        int count = e.getPointerCount();
        float w = Math.max(getWidth(), 1);
        float h = Math.max(getHeight(), 1);
        float aspect = w / h;

        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN: {
                activePointerId = e.getPointerId(0);
                wasMultiTouch = false;
                prevX = e.getX(0);
                prevY = e.getY(0);
                downX = prevX;
                downY = prevY;
                maxMoveDist = 0f;
                prevPinchDist = -1f;
                float ndcX = (prevX / w) * 2f - 1f;
                float ndcY = 1f - (prevY / h) * 2f;
                int consumed = NativeBridge.viewportTouch(0, ndcX, ndcY, 0f, 0f, aspect);
                toolCapturedTouch = (consumed != 0);
                notifySceneChanged();
                return true;
            }
            case MotionEvent.ACTION_POINTER_DOWN: {
                if (count >= 2) {
                    if (toolCapturedTouch) {
                        NativeBridge.viewportTouch(2, 0f, 0f, 0f, 0f, aspect);
                        toolCapturedTouch = false;
                    }
                    wasMultiTouch = true;
                    prevPinchDist = pinchDist(e);
                    prevMidX = (e.getX(0) + e.getX(1)) * 0.5f;
                    prevMidY = (e.getY(0) + e.getY(1)) * 0.5f;
                }
                return true;
            }
            case MotionEvent.ACTION_POINTER_UP: {
                int liftedIdx = e.getActionIndex();
                int remainIdx = (liftedIdx == 0 && count > 1) ? 1 : 0;
                if (remainIdx < count) {
                    activePointerId = e.getPointerId(remainIdx);
                    prevX = e.getX(remainIdx);
                    prevY = e.getY(remainIdx);
                }
                prevPinchDist = -1f;
                return true;
            }
            case MotionEvent.ACTION_MOVE: {
                if (count >= 2) {
                    wasMultiTouch = true;
                    float d = pinchDist(e);
                    float mx = (e.getX(0) + e.getX(1)) * 0.5f;
                    float my = (e.getY(0) + e.getY(1)) * 0.5f;
                    if (prevPinchDist > 0f) {
                        float dDist = prevPinchDist - d;
                        float dMx = mx - prevMidX;
                        float dMy = my - prevMidY;
                        // Guard against erratic multi-touch spikes
                        if (Math.abs(dMx) < w * 0.35f && Math.abs(dMy) < h * 0.35f) {
                            NativeBridge.orbitCamera(0f, 0f, dDist * 0.015f);
                            NativeBridge.panCamera(dMx, dMy);
                        }
                    }
                    prevPinchDist = d;
                    prevMidX = mx;
                    prevMidY = my;
                    int idx = e.findPointerIndex(activePointerId);
                    if (idx >= 0) {
                        prevX = e.getX(idx);
                        prevY = e.getY(idx);
                    }
                } else {
                    int idx = e.findPointerIndex(activePointerId);
                    if (idx < 0) {
                        activePointerId = e.getPointerId(0);
                        prevX = e.getX(0);
                        prevY = e.getY(0);
                        return true;
                    }
                    float cx = e.getX(idx), cy = e.getY(idx);
                    float dx = cx - prevX, dy = cy - prevY;
                    float distFromDown = (float) Math.hypot(cx - downX, cy - downY);
                    if (distFromDown > maxMoveDist) maxMoveDist = distFromDown;
                    prevX = cx;
                    prevY = cy;
                    // After a 2-finger pinch/pan, ignore residual single-finger drift until all fingers lift
                    if (wasMultiTouch) {
                        return true;
                    }
                    if (Math.abs(dx) > w * 0.40f || Math.abs(dy) > h * 0.40f) {
                        return true;
                    }
                    if (toolCapturedTouch) {
                        float ndcX = (cx / w) * 2f - 1f;
                        float ndcY = 1f - (cy / h) * 2f;
                        NativeBridge.viewportTouch(1, ndcX, ndcY, dx, dy, aspect);
                    } else {
                        NativeBridge.orbitCamera(-dx * 0.38f * orbitSensitivity, (invertOrbitY ? -dy : dy) * 0.38f * orbitSensitivity, 0f);
                    }
                }
                return true;
            }
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL: {
                float ndcX = (e.getX() / w) * 2f - 1f;
                float ndcY = 1f - (e.getY() / h) * 2f;
                if (toolCapturedTouch) {
                    NativeBridge.viewportTouch(2, ndcX, ndcY, 0f, 0f, aspect);
                    notifySceneChanged();
                } else if (e.getActionMasked() == MotionEvent.ACTION_UP && !wasMultiTouch) {
                    float tapSlop = 14f * getResources().getDisplayMetrics().density;
                    if (maxMoveDist < tapSlop) {
                        int tapChanged = NativeBridge.viewportTouch(3, ndcX, ndcY, 0f, 0f, aspect);
                        if (tapChanged != 0) {
                            notifySceneChanged();
                        }
                    }
                }
                activePointerId = MotionEvent.INVALID_POINTER_ID;
                wasMultiTouch = false;
                toolCapturedTouch = false;
                prevPinchDist = -1f;
                return true;
            }
        }
        return super.onTouchEvent(e);
    }

    private float pinchDist(MotionEvent e) {
        float dx = e.getX(0) - e.getX(1);
        float dy = e.getY(0) - e.getY(1);
        return (float) Math.hypot(dx, dy);
    }
}
