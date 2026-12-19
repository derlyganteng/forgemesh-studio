package com.forgemesh.studio;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.view.MotionEvent;
import android.view.View;

/**
 * 100% Custom-Drawn Monochrome Desktop-Style Blender Film Timeline & Dopesheet Scrubber:
 * - Adapts smoothly to any resized width & height inside the movable/resizable Animator Window.
 * - Fixed top frame ruler (1..120) with vertical major gridlines spanning full dopesheet height.
 * - Distinct OBJ (orange diamonds) and CAM (cyan diamonds) dopesheet lanes with left labels.
 * - Live draggable Playhead needle with crisp top triangle handle.
 */
public class TimelineScrubberView extends View {
    public interface OnScrubListener {
        void onScrubFrame(int frame);
    }

    private final Paint tickPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gridPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint laneBgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint laneLabelPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint labelPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint objKeyPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint camKeyPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint headPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint trackBgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    private int startFrame = 1;
    private int endFrame = 120;
    private float currentFrame = 1f;
    private int[] objKeys = new int[0];
    private int[] camKeys = new int[0];
    private OnScrubListener listener;
    private final float density;

    public TimelineScrubberView(Context ctx) {
        super(ctx);
        this.density = ctx.getResources().getDisplayMetrics().density;

        tickPaint.setColor(Color.parseColor("#5A5E66"));
        tickPaint.setStrokeWidth(1f * density);

        gridPaint.setColor(Color.parseColor("#2A2C30"));
        gridPaint.setStrokeWidth(1f * density);

        laneBgPaint.setColor(Color.parseColor("#202226"));
        laneBgPaint.setStyle(Paint.Style.FILL);

        laneLabelPaint.setColor(Color.parseColor("#787E88"));
        laneLabelPaint.setTextSize(8f * density);
        laneLabelPaint.setTypeface(Typeface.MONOSPACE);
        laneLabelPaint.setTextAlign(Paint.Align.LEFT);

        labelPaint.setColor(Color.parseColor("#9AA0AA"));
        labelPaint.setTextSize(8.5f * density);
        labelPaint.setTypeface(Typeface.MONOSPACE);
        labelPaint.setTextAlign(Paint.Align.CENTER);

        objKeyPaint.setColor(Color.parseColor("#FF9A3C"));
        objKeyPaint.setStyle(Paint.Style.FILL);

        camKeyPaint.setColor(Color.parseColor("#44C8F5"));
        camKeyPaint.setStyle(Paint.Style.FILL);

        headPaint.setColor(Color.WHITE);
        headPaint.setStrokeWidth(1.8f * density);

        trackBgPaint.setColor(Color.parseColor("#161616"));
        trackBgPaint.setStyle(Paint.Style.FILL);
    }

    public void setOnScrubListener(OnScrubListener l) {
        this.listener = l;
    }

    public void updateState(float cur, int start, int end, int[] objK, int[] camK) {
        this.currentFrame = cur;
        this.startFrame = Math.max(1, start);
        this.endFrame = Math.max(this.startFrame + 1, end);
        this.objKeys = objK != null ? objK : new int[0];
        this.camKeys = camK != null ? camK : new int[0];
        invalidate();
    }

    private float leftPad() {
        return 32f * density;
    }

    private float rightPad() {
        return 12f * density;
    }

    private float frameToX(float f) {
        float lp = leftPad();
        float spanW = Math.max(1f, getWidth() - lp - rightPad());
        float frac = (f - startFrame) / (float) (endFrame - startFrame);
        return lp + Math.max(0f, Math.min(1f, frac)) * spanW;
    }

    private int xToFrame(float x) {
        float lp = leftPad();
        float spanW = Math.max(1f, getWidth() - lp - rightPad());
        float frac = Math.max(0f, Math.min(1f, (x - lp) / spanW));
        return Math.round(startFrame + frac * (endFrame - startFrame));
    }

    @Override
    protected void onDraw(Canvas c) {
        float w = getWidth();
        float h = getHeight();
        if (w <= 0 || h <= 0) return;

        float rulerY = Math.min(h * 0.34f, 20f * density);
        float lanesTop = rulerY + 2f * density;
        float lanesH = Math.max(16f * density, h - lanesTop - 4f * density);
        float laneMid = lanesTop + lanesH * 0.5f;

        // Dopesheet background
        c.drawRoundRect(0, 0, w, h, 7f * density, 7f * density, trackBgPaint);

        // Alternating channel lane backgrounds
        c.drawRect(3f * density, lanesTop, w - 3f * density, laneMid - 1f * density, laneBgPaint);

        // Horizontal ruler baseline & lane divider
        c.drawLine(4f * density, rulerY, w - 4f * density, rulerY, tickPaint);
        c.drawLine(4f * density, laneMid, w - 4f * density, laneMid, gridPaint);

        // Vertical gridlines & frame ruler ticks
        for (int f = startFrame; f <= endFrame; f++) {
            boolean major = (f == 1 || f % 20 == 0 || f == endFrame);
            boolean mid = (f % 10 == 0);
            if (!major && !mid && f % 5 != 0) continue;
            float x = frameToX(f);
            if (major) {
                c.drawLine(x, rulerY, x, h - 3f * density, gridPaint);
            }
            float th = major ? 5.5f * density : (mid ? 3.8f * density : 2.2f * density);
            c.drawLine(x, rulerY - th, x, rulerY, tickPaint);
            if (major) {
                c.drawText(String.valueOf(f), x, rulerY - 7f * density, labelPaint);
            }
        }

        // Left Channel Labels (OBJ / CAM)
        float objY = lanesTop + lanesH * 0.25f;
        float camY = lanesTop + lanesH * 0.75f;
        c.drawText("OBJ", 6f * density, objY + 3f * density, laneLabelPaint);
        c.drawText("CAM", 6f * density, camY + 3f * density, laneLabelPaint);

        // Object Keyframe Diamonds (Orange)
        float dRad = Math.min(5.2f * density, Math.max(3.6f * density, lanesH * 0.14f));
        for (int kf : objKeys) {
            drawDiamond(c, frameToX(kf), objY, dRad, objKeyPaint);
        }

        // Film Camera Keyframe Diamonds (Cyan)
        float cRad = Math.min(4.6f * density, Math.max(3.2f * density, lanesH * 0.12f));
        for (int kf : camKeys) {
            drawDiamond(c, frameToX(kf), camY, cRad, camKeyPaint);
        }

        // Playhead Needle
        float hx = frameToX(currentFrame);
        c.drawLine(hx, 2f * density, hx, h - 2f * density, headPaint);
        Path tri = new Path();
        tri.moveTo(hx - 4.5f * density, 2f * density);
        tri.lineTo(hx + 4.5f * density, 2f * density);
        tri.lineTo(hx, 8.5f * density);
        tri.close();
        headPaint.setStyle(Paint.Style.FILL);
        c.drawPath(tri, headPaint);
        headPaint.setStyle(Paint.Style.STROKE);
    }

    private void drawDiamond(Canvas c, float cx, float cy, float r, Paint p) {
        Path path = new Path();
        path.moveTo(cx, cy - r);
        path.lineTo(cx + r, cy);
        path.lineTo(cx, cy + r);
        path.lineTo(cx - r, cy);
        path.close();
        c.drawPath(path, p);
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        int act = e.getActionMasked();
        if (act == MotionEvent.ACTION_DOWN || act == MotionEvent.ACTION_MOVE) {
            if (getParent() != null) getParent().requestDisallowInterceptTouchEvent(true);
            int f = xToFrame(e.getX());
            currentFrame = f;
            invalidate();
            if (listener != null) listener.onScrubFrame(f);
            return true;
        }
        return super.onTouchEvent(e);
    }
}
