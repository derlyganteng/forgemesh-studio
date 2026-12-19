package com.forgemesh.studio;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.MotionEvent;
import android.view.View;

import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Blender-style interactive F-Curve Graph Editor for the Desktop Animator Window.
 * Renders X (red), Y (green), and Z (blue) position curves with keyframe diamonds
 * and live horizontal playhead scrubbing.
 */
public class GraphEditorView extends View {
    public interface OnScrubListener {
        void onScrubFrame(int frame);
    }

    private int totalFrames = 120;
    private int currentFrame = 1;
    private float[] keyFrames = new float[0];
    private float[] keyX = new float[0];
    private float[] keyY = new float[0];
    private float[] keyZ = new float[0];
    private OnScrubListener scrubListener;

    private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gridPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint axisPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint curveX = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint curveY = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint curveZ = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint playheadPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint dotPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint textPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    public GraphEditorView(Context ctx) {
        super(ctx);
        bgPaint.setColor(0xFF121418);
        gridPaint.setColor(0x22FFFFFF);
        gridPaint.setStrokeWidth(1f);
        axisPaint.setColor(0x48FFFFFF);
        axisPaint.setStrokeWidth(1.5f);

        setupCurve(curveX, 0xFFF25F5C);
        setupCurve(curveY, 0xFF3AD278);
        setupCurve(curveZ, 0xFF4C9AFF);

        playheadPaint.setColor(0xFF5EA8FF);
        playheadPaint.setStrokeWidth(2.4f);

        dotPaint.setStyle(Paint.Style.FILL);

        textPaint.setColor(0x88DCE2EC);
        textPaint.setTextSize(21f);
    }

    private static void setupCurve(Paint p, int col) {
        p.setColor(col);
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(2.6f);
        p.setStrokeCap(Paint.Cap.ROUND);
        p.setStrokeJoin(Paint.Join.ROUND);
    }

    public void setAccentColor(int accent) {
        playheadPaint.setColor(accent);
        invalidate();
    }

    public void setOnScrubListener(OnScrubListener l) {
        this.scrubListener = l;
    }

    public void setData(int curFrame, int totFrames, JSONArray fcurves) {
        this.currentFrame = Math.max(1, curFrame);
        this.totalFrames = Math.max(2, totFrames);
        if (fcurves != null && fcurves.length() > 0) {
            int n = fcurves.length();
            keyFrames = new float[n];
            keyX = new float[n];
            keyY = new float[n];
            keyZ = new float[n];
            for (int i = 0; i < n; i++) {
                JSONObject o = fcurves.optJSONObject(i);
                if (o != null) {
                    keyFrames[i] = (float) o.optDouble("f", 1.0);
                    keyX[i] = (float) o.optDouble("x", 0.0);
                    keyY[i] = (float) o.optDouble("y", 0.0);
                    keyZ[i] = (float) o.optDouble("z", 0.0);
                }
            }
        } else {
            keyFrames = new float[0];
            keyX = new float[0];
            keyY = new float[0];
            keyZ = new float[0];
        }
        invalidate();
    }

    @Override
    protected void onDraw(Canvas c) {
        super.onDraw(c);
        float w = getWidth();
        float h = getHeight();
        c.drawColor(bgPaint.getColor());

        float padL = 14f, padR = 14f, padT = 14f, padB = 18f;
        float gw = Math.max(1f, w - padL - padR);
        float gh = Math.max(1f, h - padT - padB);
        float midY = padT + gh * 0.5f;

        for (int i = 0; i <= 6; i++) {
            float x = padL + (gw * i / 6f);
            c.drawLine(x, padT, x, padT + gh, gridPaint);
        }
        c.drawLine(padL, midY, padL + gw, midY, axisPaint);
        c.drawLine(padL, padT + gh * 0.25f, padL + gw, padT + gh * 0.25f, gridPaint);
        c.drawLine(padL, padT + gh * 0.75f, padL + gw, padT + gh * 0.75f, gridPaint);

        if (keyFrames.length >= 1) {
            float maxAbs = 1.5f;
            for (int i = 0; i < keyFrames.length; i++) {
                maxAbs = Math.max(maxAbs, Math.abs(keyX[i]));
                maxAbs = Math.max(maxAbs, Math.abs(keyY[i]));
                maxAbs = Math.max(maxAbs, Math.abs(keyZ[i]));
            }
            maxAbs *= 1.18f;

            drawChannel(c, keyX, curveX, padL, gw, midY, gh * 0.45f, maxAbs);
            drawChannel(c, keyY, curveY, padL, gw, midY, gh * 0.45f, maxAbs);
            drawChannel(c, keyZ, curveZ, padL, gw, midY, gh * 0.45f, maxAbs);
        } else {
            textPaint.setTextAlign(Paint.Align.CENTER);
            c.drawText("Insert Keyframes (I) to view X/Y/Z F-Curves", w * 0.5f, midY - 6f, textPaint);
        }

        float px = padL + ((currentFrame - 1f) / Math.max(1f, totalFrames - 1f)) * gw;
        c.drawLine(px, padT, px, padT + gh, playheadPaint);
    }

    private void drawChannel(Canvas c, float[] vals, Paint paint, float padL, float gw, float midY, float halfH, float maxAbs) {
        int n = keyFrames.length;
        Path path = new Path();
        for (int i = 0; i < n; i++) {
            float x = padL + ((keyFrames[i] - 1f) / Math.max(1f, totalFrames - 1f)) * gw;
            float y = midY - (vals[i] / maxAbs) * halfH;
            if (i == 0) {
                path.moveTo(x, y);
            } else {
                float px = padL + ((keyFrames[i - 1] - 1f) / Math.max(1f, totalFrames - 1f)) * gw;
                float py = midY - (vals[i - 1] / maxAbs) * halfH;
                float cx = (px + x) * 0.5f;
                path.cubicTo(cx, py, cx, y, x, y);
            }
        }
        if (n >= 2) {
            c.drawPath(path, paint);
        }
        dotPaint.setColor(paint.getColor());
        for (int i = 0; i < n; i++) {
            float x = padL + ((keyFrames[i] - 1f) / Math.max(1f, totalFrames - 1f)) * gw;
            float y = midY - (vals[i] / maxAbs) * halfH;
            c.drawCircle(x, y, 4.8f, dotPaint);
        }
    }

    @Override
    public boolean onTouchEvent(MotionEvent ev) {
        int a = ev.getActionMasked();
        if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_MOVE) {
            getParent().requestDisallowInterceptTouchEvent(true);
            float padL = 14f, padR = 14f;
            float gw = Math.max(1f, getWidth() - padL - padR);
            float t = Math.max(0f, Math.min(1f, (ev.getX() - padL) / gw));
            int f = Math.max(1, Math.min(totalFrames, Math.round(1f + t * (totalFrames - 1f))));
            if (f != currentFrame) {
                currentFrame = f;
                invalidate();
                if (scrubListener != null) scrubListener.onScrubFrame(f);
            }
            return true;
        }
        return super.onTouchEvent(ev);
    }
}
