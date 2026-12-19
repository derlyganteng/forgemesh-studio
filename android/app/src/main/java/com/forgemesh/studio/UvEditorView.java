package com.forgemesh.studio;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.MotionEvent;
import android.view.View;

/**
 * Interactive 2D UV Canvas Editor ([0, 1]^2 UV tile).
 * - Renders subtle 8x8 UV checkerboard, [0, 1] tile boundary, and live UV wireframe edges.
 * - 1-finger drag pans UVs; 2-finger pinch scales UVs live on the selected mesh.
 * - Uses pointer-ID tracking and post-pinch lock so UVs never snap when lifting a finger.
 */
public class UvEditorView extends View {
    public interface OnUvChangedListener {
        void onUvChanged();
    }

    private float[] uvEdges = new float[0];
    private OnUvChangedListener listener;

    private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint tileLightPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint tileDarkPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gridLinePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint borderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint edgePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint vertPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint labelPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF uvRect = new RectF();

    private int activePointerId = MotionEvent.INVALID_POINTER_ID;
    private float lastX, lastY;
    private float lastPinchDist = -1f;
    private boolean wasPinching = false;

    public UvEditorView(Context ctx) {
        super(ctx);
        bgPaint.setColor(0xFF141518);
        tileLightPaint.setColor(0xFF23262E);
        tileDarkPaint.setColor(0xFF1B1E25);

        gridLinePaint.setColor(0x28FFFFFF);
        gridLinePaint.setStyle(Paint.Style.STROKE);
        gridLinePaint.setStrokeWidth(1f);

        borderPaint.setColor(0x66FFFFFF);
        borderPaint.setStyle(Paint.Style.STROKE);
        borderPaint.setStrokeWidth(1.5f);

        edgePaint.setColor(0xFF5EA8FF);
        edgePaint.setStyle(Paint.Style.STROKE);
        edgePaint.setStrokeWidth(1.8f);
        edgePaint.setStrokeCap(Paint.Cap.ROUND);

        vertPaint.setColor(0xFFEAF2FF);
        vertPaint.setStyle(Paint.Style.FILL);

        labelPaint.setColor(0x88FFFFFF);
        labelPaint.setTextSize(22f);
    }

    public void setAccentColor(int accent) {
        edgePaint.setColor(accent);
        invalidate();
    }

    public void setOnUvChangedListener(OnUvChangedListener l) {
        this.listener = l;
    }

    public void refreshUvData() {
        float[] buf = NativeBridge.getUvWireframeBuffer();
        uvEdges = (buf != null) ? buf : new float[0];
        invalidate();
    }

    private void computeUvRect() {
        float w = getWidth();
        float h = getHeight();
        float pad = Math.max(10f, Math.min(w, h) * 0.06f);
        float side = Math.max(1f, Math.min(w, h) - pad * 2f);
        float left = (w - side) * 0.5f;
        float top = (h - side) * 0.5f;
        uvRect.set(left, top, left + side, top + side);
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        canvas.drawColor(bgPaint.getColor());
        computeUvRect();

        float left = uvRect.left;
        float top = uvRect.top;
        float side = uvRect.width();
        float cell = side / 8f;

        for (int row = 0; row < 8; row++) {
            for (int col = 0; col < 8; col++) {
                Paint p = ((row + col) % 2 == 0) ? tileLightPaint : tileDarkPaint;
                canvas.drawRect(
                    left + col * cell,
                    top + row * cell,
                    left + (col + 1) * cell,
                    top + (row + 1) * cell,
                    p
                );
            }
        }

        for (int i = 1; i < 4; i++) {
            float pos = i * (side * 0.25f);
            canvas.drawLine(left + pos, top, left + pos, top + side, gridLinePaint);
            canvas.drawLine(left, top + pos, left + side, top + pos, gridLinePaint);
        }

        canvas.drawRect(uvRect, borderPaint);

        if (uvEdges != null && uvEdges.length >= 4) {
            int count = uvEdges.length / 4;
            float vr = Math.max(2f, side * 0.009f);
            for (int i = 0; i < count; i++) {
                int base = i * 4;
                float u0 = uvEdges[base];
                float v0 = uvEdges[base + 1];
                float u1 = uvEdges[base + 2];
                float v1 = uvEdges[base + 3];
                float x0 = left + u0 * side;
                float y0 = top + (1f - v0) * side;
                float x1 = left + u1 * side;
                float y1 = top + (1f - v1) * side;
                canvas.drawLine(x0, y0, x1, y1, edgePaint);
                if (count <= 400) {
                    canvas.drawCircle(x0, y0, vr, vertPaint);
                    canvas.drawCircle(x1, y1, vr, vertPaint);
                }
            }
        } else {
            labelPaint.setTextAlign(Paint.Align.CENTER);
            canvas.drawText("No UVs", uvRect.centerX(), uvRect.centerY() + 8f, labelPaint);
        }
    }

    private static float pinchDist(MotionEvent ev) {
        if (ev.getPointerCount() < 2) return -1f;
        float dx = ev.getX(0) - ev.getX(1);
        float dy = ev.getY(0) - ev.getY(1);
        return (float) Math.hypot(dx, dy);
    }

    @Override
    public boolean onTouchEvent(MotionEvent ev) {
        int action = ev.getActionMasked();
        computeUvRect();
        float side = Math.max(1f, uvRect.width());

        switch (action) {
            case MotionEvent.ACTION_DOWN:
                activePointerId = ev.getPointerId(0);
                lastX = ev.getX(0);
                lastY = ev.getY(0);
                lastPinchDist = -1f;
                wasPinching = false;
                getParent().requestDisallowInterceptTouchEvent(true);
                return true;

            case MotionEvent.ACTION_POINTER_DOWN:
                if (ev.getPointerCount() >= 2) {
                    lastPinchDist = pinchDist(ev);
                    wasPinching = true;
                }
                return true;

            case MotionEvent.ACTION_MOVE:
                if (ev.getPointerCount() >= 2) {
                    float d = pinchDist(ev);
                    if (lastPinchDist > 8f && d > 8f) {
                        float scale = d / lastPinchDist;
                        if (Math.abs(scale - 1f) > 0.003f) {
                            NativeBridge.transformUv(0f, 0f, 0f, scale);
                            refreshUvData();
                            if (listener != null) listener.onUvChanged();
                        }
                    }
                    lastPinchDist = d;
                    wasPinching = true;
                    return true;
                }
                if (wasPinching) return true;
                int idx = ev.findPointerIndex(activePointerId);
                if (idx >= 0) {
                    float x = ev.getX(idx);
                    float y = ev.getY(idx);
                    float du = (x - lastX) / side;
                    float dv = -(y - lastY) / side;
                    lastX = x;
                    lastY = y;
                    if (Math.abs(du) > 1e-4f || Math.abs(dv) > 1e-4f) {
                        NativeBridge.transformUv(du, dv, 0f, 1f);
                        refreshUvData();
                        if (listener != null) listener.onUvChanged();
                    }
                }
                return true;

            case MotionEvent.ACTION_POINTER_UP:
                int upIdx = ev.getActionIndex();
                int upId = ev.getPointerId(upIdx);
                if (upId == activePointerId) {
                    int newIdx = (upIdx == 0) ? 1 : 0;
                    if (newIdx < ev.getPointerCount()) {
                        activePointerId = ev.getPointerId(newIdx);
                        lastX = ev.getX(newIdx);
                        lastY = ev.getY(newIdx);
                    }
                }
                lastPinchDist = -1f;
                return true;

            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                activePointerId = MotionEvent.INVALID_POINTER_ID;
                lastPinchDist = -1f;
                wasPinching = false;
                return true;
        }
        return super.onTouchEvent(ev);
    }
}
