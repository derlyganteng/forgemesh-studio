package com.forgemesh.studio;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.DashPathEffect;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.MotionEvent;
import android.view.View;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.Locale;

/**
 * Video-editor-style interactive Animator Graph Editor (After Effects / Alight Motion / Blender).
 *
 * Modes:
 *  - MODE_CURVE (0): Normalized 0..1 Easing & Speed Graph for the active keyframe segment with
 *    overshoot headroom, velocity bell-curve fill, live playhead dot, and touch-draggable
 *    P1 / P2 cubic-bezier handles.
 *  - MODE_VALUES (1): Multi-channel X/Y/Z F-Curve value graph (Pos / Rot / Scale) evaluated with
 *    each segment's real easing & cubic-bezier curve, draggable keyframe diamonds, and playhead scrub.
 */
public class GraphEditorView extends View {
    public static final int MODE_CURVE = 0;
    public static final int MODE_VALUES = 1;

    public static final int CHANNEL_POS = 0;
    public static final int CHANNEL_ROT = 1;
    public static final int CHANNEL_SCALE = 2;

    public interface OnScrubListener {
        void onScrubFrame(int frame);
    }

    public interface OnCurveChangeListener {
        void onCurveChanged(int segmentStartFrame, String easing, float x1, float y1, float x2, float y2, boolean commit);
    }

    public interface OnValueChangeListener {
        void onValueChanged(int frame, String channel, int axis, float value, boolean commit);
    }

    public interface OnSegmentInfoListener {
        void onSegmentInfo(String label);
    }

    private int mode = MODE_CURVE;
    private int channel = CHANNEL_POS;

    private float currentFrame = 1f;
    private int startFrame = 1;
    private int totalFrames = 120;
    private String selectedName = "";

    // Keyframe data from Rust timeline JSON
    private int[] kfFrame = new int[0];
    private float[][] kfPos = new float[0][3];
    private float[][] kfRot = new float[0][3];
    private float[][] kfScale = new float[0][3];
    private String[] kfEasing = new String[0];
    private float[][] kfCurve = new float[0][4];

    // Active segment index (segment i connects kfFrame[i] -> kfFrame[i+1])
    private int selectedSegment = 0;
    private boolean userLockedSegment = false;

    // Live editable curve state (works even when < 2 keys as a live preview)
    private String activeEasing = "Bezier";
    private float cX1 = 0.42f, cY1 = 0.00f, cX2 = 0.58f, cY2 = 1.00f;

    // Dragging state
    private int dragHandle = 0; // 0=none, 1=P1, 2=P2
    private int dragKeyIdx = -1;
    private int dragKeyAxis = -1;
    private float cachedMaxAbs = 2f;
    private long lastEmitMs = 0L;

    private OnScrubListener scrubListener;
    private OnCurveChangeListener curveListener;
    private OnValueChangeListener valueListener;
    private OnSegmentInfoListener segmentInfoListener;

    private final float density;

    private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint boxPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gridPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint dashPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint refDiagPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint speedFillPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint speedStrokePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint mainCurvePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint mainCurveGlow = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint armP1Paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint armP2Paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint handleFillPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint handleRingPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint curveX = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint curveY = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint curveZ = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint playheadPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint dotPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint textPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint subTextPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    private int accentColor = 0xFF5EA8FF;

    public GraphEditorView(Context ctx) {
        super(ctx);
        density = ctx.getResources().getDisplayMetrics().density;

        bgPaint.setColor(0xFF101216);
        boxPaint.setColor(0xFF161A21);
        boxPaint.setStyle(Paint.Style.FILL);

        gridPaint.setColor(0x20FFFFFF);
        gridPaint.setStrokeWidth(1f);

        dashPaint.setColor(0x45FFFFFF);
        dashPaint.setStyle(Paint.Style.STROKE);
        dashPaint.setStrokeWidth(1.2f);
        dashPaint.setPathEffect(new DashPathEffect(new float[]{dp(4), dp(4)}, 0f));

        refDiagPaint.setColor(0x2AFFFFFF);
        refDiagPaint.setStyle(Paint.Style.STROKE);
        refDiagPaint.setStrokeWidth(1.2f);
        refDiagPaint.setPathEffect(new DashPathEffect(new float[]{dp(3), dp(5)}, 0f));

        speedFillPaint.setColor(0x2844C8F5);
        speedFillPaint.setStyle(Paint.Style.FILL);

        speedStrokePaint.setColor(0x6644C8F5);
        speedStrokePaint.setStyle(Paint.Style.STROKE);
        speedStrokePaint.setStrokeWidth(dp(1.2f));

        mainCurveGlow.setColor(0x385EA8FF);
        mainCurveGlow.setStyle(Paint.Style.STROKE);
        mainCurveGlow.setStrokeWidth(dp(6f));
        mainCurveGlow.setStrokeCap(Paint.Cap.ROUND);
        mainCurveGlow.setStrokeJoin(Paint.Join.ROUND);

        mainCurvePaint.setColor(0xFFF4F7FC);
        mainCurvePaint.setStyle(Paint.Style.STROKE);
        mainCurvePaint.setStrokeWidth(dp(2.6f));
        mainCurvePaint.setStrokeCap(Paint.Cap.ROUND);
        mainCurvePaint.setStrokeJoin(Paint.Join.ROUND);

        armP1Paint.setColor(0xCC44C8F5);
        armP1Paint.setStyle(Paint.Style.STROKE);
        armP1Paint.setStrokeWidth(dp(1.8f));

        armP2Paint.setColor(0xCCFFB347);
        armP2Paint.setStyle(Paint.Style.STROKE);
        armP2Paint.setStrokeWidth(dp(1.8f));

        handleFillPaint.setStyle(Paint.Style.FILL);
        handleRingPaint.setStyle(Paint.Style.STROKE);
        handleRingPaint.setStrokeWidth(dp(2f));

        setupCurve(curveX, 0xFFF25F5C);
        setupCurve(curveY, 0xFF3AD278);
        setupCurve(curveZ, 0xFF4C9AFF);

        playheadPaint.setColor(accentColor);
        playheadPaint.setStrokeWidth(dp(1.8f));

        dotPaint.setStyle(Paint.Style.FILL);

        textPaint.setColor(0xFFDCE2EC);
        textPaint.setTextSize(dp(10.5f));

        subTextPaint.setColor(0x88AEB7C6);
        subTextPaint.setTextSize(dp(9.5f));
    }

    private float dp(float v) {
        return v * density;
    }

    private void setupCurve(Paint p, int col) {
        p.setColor(col);
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(dp(2.2f));
        p.setStrokeCap(Paint.Cap.ROUND);
        p.setStrokeJoin(Paint.Join.ROUND);
    }

    public void setAccentColor(int accent) {
        this.accentColor = accent;
        playheadPaint.setColor(accent);
        mainCurveGlow.setColor((accent & 0x00FFFFFF) | 0x38000000);
        invalidate();
    }

    public void setOnScrubListener(OnScrubListener l) {
        this.scrubListener = l;
    }

    public void setOnCurveChangeListener(OnCurveChangeListener l) {
        this.curveListener = l;
    }

    public void setOnValueChangeListener(OnValueChangeListener l) {
        this.valueListener = l;
    }

    public void setOnSegmentInfoListener(OnSegmentInfoListener l) {
        this.segmentInfoListener = l;
    }

    public void setMode(int m) {
        this.mode = (m == MODE_VALUES) ? MODE_VALUES : MODE_CURVE;
        invalidate();
    }

    public int getMode() {
        return mode;
    }

    public void setChannel(int ch) {
        this.channel = Math.max(CHANNEL_POS, Math.min(CHANNEL_SCALE, ch));
        invalidate();
    }

    public int getChannel() {
        return channel;
    }

    public String getChannelName() {
        if (channel == CHANNEL_ROT) return "rot";
        if (channel == CHANNEL_SCALE) return "scale";
        return "pos";
    }

    public void stepSegment(int delta) {
        int segCount = Math.max(0, kfFrame.length - 1);
        if (segCount <= 0) return;
        selectedSegment = (selectedSegment + delta + segCount) % segCount;
        userLockedSegment = true;
        syncActiveCurveFromSegment();
        notifySegmentInfo();
        invalidate();
    }

    public int getActiveSegmentStartFrame() {
        if (kfFrame.length == 0) return Math.round(currentFrame);
        int idx = Math.max(0, Math.min(kfFrame.length - 1, selectedSegment));
        return kfFrame[idx];
    }

    public String getActiveEasing() {
        return activeEasing;
    }

    public float[] getActiveCurve() {
        return new float[]{cX1, cY1, cX2, cY2};
    }

    public void applyPreset(String easing, float x1, float y1, float x2, float y2) {
        activeEasing = easing;
        cX1 = clamp(x1, 0f, 1f);
        cY1 = clamp(y1, -0.8f, 1.8f);
        cX2 = clamp(x2, 0f, 1f);
        cY2 = clamp(y2, -0.8f, 1.8f);
        if (kfFrame.length > 0) {
            int idx = Math.max(0, Math.min(kfFrame.length - 1, selectedSegment));
            kfEasing[idx] = activeEasing;
            kfCurve[idx][0] = cX1;
            kfCurve[idx][1] = cY1;
            kfCurve[idx][2] = cX2;
            kfCurve[idx][3] = cY2;
        }
        invalidate();
        if (curveListener != null) {
            curveListener.onCurveChanged(getActiveSegmentStartFrame(), activeEasing, cX1, cY1, cX2, cY2, true);
        }
    }

    public void updateFromTimelineJson(JSONObject tl) {
        if (tl == null) return;
        // Avoid stomping live handle drag with stale poll frames
        if (dragHandle != 0 || dragKeyIdx >= 0) return;

        currentFrame = (float) tl.optDouble("frame", 1.0);
        startFrame = tl.optInt("start", 1);
        totalFrames = Math.max(startFrame + 1, tl.optInt("end", 120));
        selectedName = tl.optString("selected_name", "");

        JSONArray arr = tl.optJSONArray("fcurves");
        int n = arr != null ? arr.length() : 0;
        kfFrame = new int[n];
        kfPos = new float[n][3];
        kfRot = new float[n][3];
        kfScale = new float[n][3];
        kfEasing = new String[n];
        kfCurve = new float[n][4];

        for (int i = 0; i < n; i++) {
            JSONObject o = arr.optJSONObject(i);
            if (o == null) continue;
            kfFrame[i] = o.optInt("f", 1);
            readVec3(o.optJSONArray("p"), kfPos[i], 0f);
            readVec3(o.optJSONArray("r"), kfRot[i], 0f);
            readVec3(o.optJSONArray("s"), kfScale[i], 1f);
            kfEasing[i] = o.optString("e", "Bezier");
            JSONArray ca = o.optJSONArray("c");
            if (ca != null && ca.length() >= 4) {
                kfCurve[i][0] = (float) ca.optDouble(0, 0.42);
                kfCurve[i][1] = (float) ca.optDouble(1, 0.00);
                kfCurve[i][2] = (float) ca.optDouble(2, 0.58);
                kfCurve[i][3] = (float) ca.optDouble(3, 1.00);
            } else {
                kfCurve[i][0] = 0.42f;
                kfCurve[i][1] = 0.00f;
                kfCurve[i][2] = 0.58f;
                kfCurve[i][3] = 1.00f;
            }
        }

        int segCount = Math.max(0, n - 1);
        if (segCount == 0) {
            selectedSegment = 0;
            userLockedSegment = false;
        } else {
            if (!userLockedSegment || selectedSegment >= segCount) {
                // Auto-select the segment containing currentFrame
                int found = 0;
                for (int i = 0; i < segCount; i++) {
                    if (currentFrame >= kfFrame[i] && currentFrame <= kfFrame[i + 1]) {
                        found = i;
                        break;
                    }
                    if (currentFrame > kfFrame[i + 1]) {
                        found = i;
                    }
                }
                selectedSegment = found;
            }
            syncActiveCurveFromSegment();
        }
        notifySegmentInfo();
        invalidate();
    }

    private void syncActiveCurveFromSegment() {
        if (kfFrame.length == 0) return;
        int idx = Math.max(0, Math.min(kfFrame.length - 1, selectedSegment));
        activeEasing = kfEasing[idx];
        cX1 = kfCurve[idx][0];
        cY1 = kfCurve[idx][1];
        cX2 = kfCurve[idx][2];
        cY2 = kfCurve[idx][3];
    }

    private void notifySegmentInfo() {
        if (segmentInfoListener == null) return;
        if (kfFrame.length >= 2) {
            int idx = Math.max(0, Math.min(kfFrame.length - 2, selectedSegment));
            segmentInfoListener.onSegmentInfo(
                String.format(Locale.US, "F%d→F%d (%d/%d)", kfFrame[idx], kfFrame[idx + 1], idx + 1, kfFrame.length - 1)
            );
        } else if (kfFrame.length == 1) {
            segmentInfoListener.onSegmentInfo("1 Key (Add 2nd)");
        } else {
            segmentInfoListener.onSegmentInfo(selectedName.isEmpty() ? "No Keys" : selectedName + " · 0 Keys");
        }
    }

    private static void readVec3(JSONArray a, float[] dst, float def) {
        if (a != null && a.length() >= 3) {
            dst[0] = (float) a.optDouble(0, def);
            dst[1] = (float) a.optDouble(1, def);
            dst[2] = (float) a.optDouble(2, def);
        } else {
            dst[0] = def;
            dst[1] = def;
            dst[2] = def;
        }
    }

    // ==================== MATH (1:1 parity with Rust anim.rs) ====================

    private static float clamp(float v, float lo, float hi) {
        return Math.max(lo, Math.min(hi, v));
    }

    public static float evalCubicBezier(float x, float x1, float y1, float x2, float y2) {
        x = clamp(x, 0f, 1f);
        if (x <= 0f) return 0f;
        if (x >= 1f) return 1f;
        x1 = clamp(x1, 0f, 1f);
        y1 = clamp(y1, -0.8f, 1.8f);
        x2 = clamp(x2, 0f, 1f);
        y2 = clamp(y2, -0.8f, 1.8f);

        float lo = 0f, hi = 1f, u = x;
        for (int i = 0; i < 6; i++) {
            float inv = 1f - u;
            float bx = 3f * inv * inv * u * x1 + 3f * inv * u * u * x2 + u * u * u;
            float fx = bx - x;
            if (Math.abs(fx) < 1e-5f) break;
            if (fx < 0f) lo = u; else hi = u;
            float dbx = 3f * inv * inv * x1 + 6f * inv * u * (x2 - x1) + 3f * u * u * (1f - x2);
            if (Math.abs(dbx) > 1e-5f) {
                float next = u - fx / dbx;
                if (next > lo && next < hi) {
                    u = next;
                    continue;
                }
            }
            u = 0.5f * (lo + hi);
        }
        for (int i = 0; i < 8; i++) {
            float inv = 1f - u;
            float bx = 3f * inv * inv * u * x1 + 3f * inv * u * u * x2 + u * u * u;
            float fx = bx - x;
            if (Math.abs(fx) < 1e-5f) break;
            if (fx < 0f) lo = u; else hi = u;
            u = 0.5f * (lo + hi);
        }
        float inv = 1f - u;
        return 3f * inv * inv * u * y1 + 3f * inv * u * u * y2 + u * u * u;
    }

    public static float evalEasing(String easing, float t, float x1, float y1, float x2, float y2) {
        float u = clamp(t, 0f, 1f);
        if ("Linear".equalsIgnoreCase(easing)) return u;
        if ("Step".equalsIgnoreCase(easing)) return u >= 1f ? 1f : 0f;
        if ("Bounce".equalsIgnoreCase(easing)) {
            float n1 = 7.5625f, d1 = 2.75f;
            if (u < 1f / d1) return n1 * u * u;
            if (u < 2f / d1) { float x = u - 1.5f / d1; return n1 * x * x + 0.75f; }
            if (u < 2.5f / d1) { float x = u - 2.25f / d1; return n1 * x * x + 0.9375f; }
            float x = u - 2.625f / d1;
            return n1 * x * x + 0.984375f;
        }
        return evalCubicBezier(u, x1, y1, x2, y2);
    }

    // ==================== LAYOUT GEOMETRY FOR CURVE MODE ====================

    private void getCurveRect(float[] out) {
        float w = getWidth();
        float h = getHeight();
        float padL = dp(26f);
        float padR = dp(18f);
        float padT = dp(20f);
        float padB = dp(16f);
        float innerH = Math.max(dp(40f), h - padT - padB);
        float headroom = innerH * 0.20f;
        out[0] = padL;
        out[1] = padT;
        out[2] = Math.max(padL + dp(40f), w - padR);
        out[3] = padT + innerH;
        out[4] = padT + headroom;
        out[5] = padT + innerH - headroom;
    }

    private float normToScreenX(float nx, float[] r) {
        return r[0] + nx * (r[2] - r[0]);
    }

    private float normToScreenY(float ny, float[] r) {
        return r[5] - ny * (r[5] - r[4]);
    }

    private float screenToNormX(float sx, float[] r) {
        return clamp((sx - r[0]) / Math.max(1f, r[2] - r[0]), 0f, 1f);
    }

    private float screenToNormY(float sy, float[] r) {
        return clamp((r[5] - sy) / Math.max(1f, r[5] - r[4]), -0.75f, 1.75f);
    }

    // ==================== DRAWING ====================

    @Override
    protected void onDraw(Canvas c) {
        super.onDraw(c);
        c.drawColor(bgPaint.getColor());
        if (mode == MODE_CURVE) {
            drawCurveEditor(c);
        } else {
            drawValueCurves(c);
        }
    }

    private void drawCurveEditor(Canvas c) {
        float[] r = new float[6];
        getCurveRect(r);
        float left = r[0], right = r[2], boxTop = r[4], boxBottom = r[5];
        float bw = right - left;
        float bh = boxBottom - boxTop;

        c.drawRect(left, boxTop, right, boxBottom, boxPaint);

        for (int i = 0; i <= 4; i++) {
            float gx = left + bw * (i / 4f);
            float gy = boxTop + bh * (i / 4f);
            c.drawLine(gx, r[1], gx, r[3], gridPaint);
            c.drawLine(left, gy, right, gy, gridPaint);
        }

        c.drawLine(left, boxTop, right, boxTop, dashPaint);
        c.drawLine(left, boxBottom, right, boxBottom, dashPaint);
        c.drawLine(left, boxBottom, right, boxTop, refDiagPaint);

        subTextPaint.setTextAlign(Paint.Align.RIGHT);
        c.drawText("1", left - dp(5f), boxTop + dp(3.5f), subTextPaint);
        c.drawText("0", left - dp(5f), boxBottom + dp(3.5f), subTextPaint);

        int steps = 64;
        float[] ys = new float[steps + 1];
        float[] speeds = new float[steps + 1];
        float maxSpeed = 0.001f;
        for (int i = 0; i <= steps; i++) {
            float t = i / (float) steps;
            ys[i] = evalEasing(activeEasing, t, cX1, cY1, cX2, cY2);
        }
        for (int i = 0; i <= steps; i++) {
            int prev = Math.max(0, i - 1);
            int next = Math.min(steps, i + 1);
            float dt = (next - prev) / (float) steps;
            float spd = Math.abs(ys[next] - ys[prev]) / Math.max(1e-4f, dt);
            speeds[i] = spd;
            if (spd > maxSpeed) maxSpeed = spd;
        }

        if (!"Step".equalsIgnoreCase(activeEasing)) {
            Path speedFill = new Path();
            Path speedLine = new Path();
            speedFill.moveTo(left, boxBottom);
            float speedCap = Math.max(2.2f, maxSpeed);
            for (int i = 0; i <= steps; i++) {
                float sx = left + (i / (float) steps) * bw;
                float normSpd = clamp(speeds[i] / speedCap, 0f, 1f);
                float sy = boxBottom - normSpd * (bh * 0.65f);
                speedFill.lineTo(sx, sy);
                if (i == 0) speedLine.moveTo(sx, sy);
                else speedLine.lineTo(sx, sy);
            }
            speedFill.lineTo(right, boxBottom);
            speedFill.close();
            c.drawPath(speedFill, speedFillPaint);
            c.drawPath(speedLine, speedStrokePaint);
        }

        Path curvePath = new Path();
        for (int i = 0; i <= steps; i++) {
            float sx = normToScreenX(i / (float) steps, r);
            float sy = normToScreenY(ys[i], r);
            if (i == 0) curvePath.moveTo(sx, sy);
            else curvePath.lineTo(sx, sy);
        }
        c.drawPath(curvePath, mainCurveGlow);
        c.drawPath(curvePath, mainCurvePaint);

        dotPaint.setColor(0xFFFFFFFF);
        c.drawCircle(left, boxBottom, dp(4f), dotPaint);
        c.drawCircle(right, boxTop, dp(4f), dotPaint);

        if ("Bezier".equalsIgnoreCase(activeEasing) || "Linear".equalsIgnoreCase(activeEasing)) {
            float p1x = normToScreenX(cX1, r);
            float p1y = normToScreenY(cY1, r);
            float p2x = normToScreenX(cX2, r);
            float p2y = normToScreenY(cY2, r);

            c.drawLine(left, boxBottom, p1x, p1y, armP1Paint);
            c.drawLine(right, boxTop, p2x, p2y, armP2Paint);

            drawHandle(c, p1x, p1y, 0xFF44C8F5, dragHandle == 1);
            drawHandle(c, p2x, p2y, 0xFFFFB347, dragHandle == 2);
        }

        if (kfFrame.length >= 2) {
            int idx = Math.max(0, Math.min(kfFrame.length - 2, selectedSegment));
            int fA = kfFrame[idx];
            int fB = kfFrame[idx + 1];
            if (fB > fA && currentFrame >= fA && currentFrame <= fB) {
                float rawT = (currentFrame - fA) / (float) (fB - fA);
                float evalY = evalEasing(activeEasing, rawT, cX1, cY1, cX2, cY2);
                float px = normToScreenX(rawT, r);
                float py = normToScreenY(evalY, r);
                c.drawLine(px, r[1], px, r[3], playheadPaint);
                dotPaint.setColor(0xFFFFFFFF);
                c.drawCircle(px, py, dp(5.5f), dotPaint);
                dotPaint.setColor(accentColor);
                c.drawCircle(px, py, dp(3.5f), dotPaint);
            }
        }

        textPaint.setTextAlign(Paint.Align.LEFT);
        String readout;
        if ("Bezier".equalsIgnoreCase(activeEasing)) {
            readout = String.format(Locale.US, "cubic-bezier(%.2f, %.2f, %.2f, %.2f)", cX1, cY1, cX2, cY2);
        } else {
            readout = activeEasing + " Curve";
        }
        c.drawText(readout, left, dp(13.5f), textPaint);

        subTextPaint.setTextAlign(Paint.Align.RIGHT);
        String hint = (kfFrame.length < 2) ? "Add 2+ Keys (+Key)" : "Drag P1/P2 · Speed";
        c.drawText(hint, right, dp(13.5f), subTextPaint);
    }

    private void drawHandle(Canvas c, float x, float y, int color, boolean active) {
        if (active) {
            handleFillPaint.setColor((color & 0x00FFFFFF) | 0x44000000);
            c.drawCircle(x, y, dp(15f), handleFillPaint);
        }
        handleFillPaint.setColor(0xFF141820);
        c.drawCircle(x, y, dp(active ? 8.5f : 7f), handleFillPaint);
        handleRingPaint.setColor(color);
        c.drawCircle(x, y, dp(active ? 8.5f : 7f), handleRingPaint);
        handleFillPaint.setColor(color);
        c.drawCircle(x, y, dp(3.2f), handleFillPaint);
    }

    private void drawValueCurves(Canvas c) {
        float w = getWidth();
        float h = getHeight();
        float padL = dp(18f), padR = dp(14f), padT = dp(18f), padB = dp(16f);
        float gw = Math.max(1f, w - padL - padR);
        float gh = Math.max(1f, h - padT - padB);
        float midY = padT + gh * 0.5f;

        for (int i = 0; i <= 6; i++) {
            float x = padL + (gw * i / 6f);
            c.drawLine(x, padT, x, padT + gh, gridPaint);
        }
        c.drawLine(padL, midY, padL + gw, midY, dashPaint);
        c.drawLine(padL, padT + gh * 0.25f, padL + gw, padT + gh * 0.25f, gridPaint);
        c.drawLine(padL, padT + gh * 0.75f, padL + gw, padT + gh * 0.75f, gridPaint);

        float[][] src = getChannelValues();
        if (kfFrame.length >= 1) {
            float maxAbs = (channel == CHANNEL_ROT) ? 45f : (channel == CHANNEL_SCALE ? 2f : 1.5f);
            for (int i = 0; i < kfFrame.length; i++) {
                maxAbs = Math.max(maxAbs, Math.abs(src[i][0]));
                maxAbs = Math.max(maxAbs, Math.abs(src[i][1]));
                maxAbs = Math.max(maxAbs, Math.abs(src[i][2]));
            }
            cachedMaxAbs = maxAbs * 1.2f;

            drawEvaluatedChannel(c, src, 0, curveX, padL, gw, midY, gh * 0.44f, cachedMaxAbs);
            drawEvaluatedChannel(c, src, 1, curveY, padL, gw, midY, gh * 0.44f, cachedMaxAbs);
            drawEvaluatedChannel(c, src, 2, curveZ, padL, gw, midY, gh * 0.44f, cachedMaxAbs);
        } else {
            textPaint.setTextAlign(Paint.Align.CENTER);
            c.drawText("Tap +Key to add X / Y / Z keyframes", w * 0.5f, midY, textPaint);
        }

        textPaint.setTextAlign(Paint.Align.LEFT);
        String chLbl = channel == CHANNEL_ROT ? "Rotation (°)" : (channel == CHANNEL_SCALE ? "Scale" : "Position");
        c.drawText(chLbl + "  X(Red) Y(Grn) Z(Blu)", padL, dp(12.5f), textPaint);
        subTextPaint.setTextAlign(Paint.Align.RIGHT);
        c.drawText("Drag ◆ or scrub", w - padR, dp(12.5f), subTextPaint);

        float span = Math.max(1f, totalFrames - startFrame);
        float px = padL + clamp((currentFrame - startFrame) / span, 0f, 1f) * gw;
        c.drawLine(px, padT, px, padT + gh, playheadPaint);
    }

    private float[][] getChannelValues() {
        if (channel == CHANNEL_ROT) return kfRot;
        if (channel == CHANNEL_SCALE) return kfScale;
        return kfPos;
    }

    private void drawEvaluatedChannel(Canvas c, float[][] src, int axis, Paint paint,
                                      float padL, float gw, float midY, float halfH, float maxAbs) {
        int n = kfFrame.length;
        float span = Math.max(1f, totalFrames - startFrame);
        if (n >= 2) {
            Path path = new Path();
            for (int i = 0; i < n - 1; i++) {
                float fA = kfFrame[i], fB = kfFrame[i + 1];
                float vA = src[i][axis], vB = src[i + 1][axis];
                int segSteps = 20;
                for (int s = 0; s <= segSteps; s++) {
                    if (i > 0 && s == 0) continue;
                    float t = s / (float) segSteps;
                    float f = fA + (fB - fA) * t;
                    float et = evalEasing(kfEasing[i], t, kfCurve[i][0], kfCurve[i][1], kfCurve[i][2], kfCurve[i][3]);
                    float v = vA + (vB - vA) * et;
                    float sx = padL + clamp((f - startFrame) / span, 0f, 1f) * gw;
                    float sy = midY - (v / maxAbs) * halfH;
                    if (i == 0 && s == 0) path.moveTo(sx, sy);
                    else path.lineTo(sx, sy);
                }
            }
            c.drawPath(path, paint);
        }

        float dRad = dp(4.5f);
        for (int i = 0; i < n; i++) {
            float sx = padL + clamp((kfFrame[i] - startFrame) / span, 0f, 1f) * gw;
            float sy = midY - (src[i][axis] / maxAbs) * halfH;
            boolean active = (i == dragKeyIdx && axis == dragKeyAxis);
            float rad = active ? dRad * 1.45f : dRad;
            Path diamond = new Path();
            diamond.moveTo(sx, sy - rad);
            diamond.lineTo(sx + rad, sy);
            diamond.lineTo(sx, sy + rad);
            diamond.lineTo(sx - rad, sy);
            diamond.close();
            dotPaint.setColor(active ? 0xFFFFFFFF : paint.getColor());
            c.drawPath(diamond, dotPaint);
        }
    }

    // ==================== TOUCH INTERACTION ====================

    @Override
    public boolean onTouchEvent(MotionEvent ev) {
        int a = ev.getActionMasked();
        float tx = ev.getX();
        float ty = ev.getY();

        if (mode == MODE_CURVE) {
            return handleCurveTouch(a, tx, ty);
        } else {
            return handleValueTouch(a, tx, ty);
        }
    }

    private boolean handleCurveTouch(int action, float tx, float ty) {
        float[] r = new float[6];
        getCurveRect(r);

        if (action == MotionEvent.ACTION_DOWN) {
            getParent().requestDisallowInterceptTouchEvent(true);
            float p1x = normToScreenX(cX1, r);
            float p1y = normToScreenY(cY1, r);
            float p2x = normToScreenX(cX2, r);
            float p2y = normToScreenY(cY2, r);
            float d1 = (float) Math.hypot(tx - p1x, ty - p1y);
            float d2 = (float) Math.hypot(tx - p2x, ty - p2y);
            float hitRadius = dp(38f);

            if (d1 <= hitRadius && d1 <= d2) {
                dragHandle = 1;
                activeEasing = "Bezier";
                invalidate();
                return true;
            } else if (d2 <= hitRadius) {
                dragHandle = 2;
                activeEasing = "Bezier";
                invalidate();
                return true;
            }
            if (kfFrame.length >= 2) {
                float nx = screenToNormX(tx, r);
                int idx = Math.max(0, Math.min(kfFrame.length - 2, selectedSegment));
                int f = Math.round(kfFrame[idx] + nx * (kfFrame[idx + 1] - kfFrame[idx]));
                currentFrame = f;
                invalidate();
                if (scrubListener != null) scrubListener.onScrubFrame(f);
            }
            return true;
        } else if (action == MotionEvent.ACTION_MOVE) {
            if (dragHandle == 1 || dragHandle == 2) {
                float nx = screenToNormX(tx, r);
                float ny = screenToNormY(ty, r);
                if (dragHandle == 1) {
                    cX1 = nx;
                    cY1 = ny;
                } else {
                    cX2 = nx;
                    cY2 = ny;
                }
                if (kfFrame.length > 0) {
                    int idx = Math.max(0, Math.min(kfFrame.length - 1, selectedSegment));
                    kfEasing[idx] = "Bezier";
                    kfCurve[idx][0] = cX1;
                    kfCurve[idx][1] = cY1;
                    kfCurve[idx][2] = cX2;
                    kfCurve[idx][3] = cY2;
                }
                invalidate();
                long now = System.currentTimeMillis();
                if (curveListener != null && now - lastEmitMs >= 32) {
                    lastEmitMs = now;
                    curveListener.onCurveChanged(getActiveSegmentStartFrame(), "Bezier", cX1, cY1, cX2, cY2, false);
                }
                return true;
            } else if (kfFrame.length >= 2) {
                float nx = screenToNormX(tx, r);
                int idx = Math.max(0, Math.min(kfFrame.length - 2, selectedSegment));
                int f = Math.round(kfFrame[idx] + nx * (kfFrame[idx + 1] - kfFrame[idx]));
                if (f != Math.round(currentFrame)) {
                    currentFrame = f;
                    invalidate();
                    if (scrubListener != null) scrubListener.onScrubFrame(f);
                }
                return true;
            }
        } else if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
            if (dragHandle != 0) {
                dragHandle = 0;
                invalidate();
                if (curveListener != null) {
                    curveListener.onCurveChanged(getActiveSegmentStartFrame(), "Bezier", cX1, cY1, cX2, cY2, true);
                }
            }
            return true;
        }
        return true;
    }

    private boolean handleValueTouch(int action, float tx, float ty) {
        float w = getWidth();
        float h = getHeight();
        float padL = dp(18f), padR = dp(14f), padT = dp(18f), padB = dp(16f);
        float gw = Math.max(1f, w - padL - padR);
        float gh = Math.max(1f, h - padT - padB);
        float midY = padT + gh * 0.5f;
        float halfH = gh * 0.44f;
        float span = Math.max(1f, totalFrames - startFrame);
        float[][] src = getChannelValues();

        if (action == MotionEvent.ACTION_DOWN) {
            getParent().requestDisallowInterceptTouchEvent(true);
            float bestDist = dp(24f);
            dragKeyIdx = -1;
            dragKeyAxis = -1;
            for (int i = 0; i < kfFrame.length; i++) {
                float sx = padL + clamp((kfFrame[i] - startFrame) / span, 0f, 1f) * gw;
                for (int ax = 0; ax < 3; ax++) {
                    float sy = midY - (src[i][ax] / Math.max(0.01f, cachedMaxAbs)) * halfH;
                    float d = (float) Math.hypot(tx - sx, ty - sy);
                    if (d < bestDist) {
                        bestDist = d;
                        dragKeyIdx = i;
                        dragKeyAxis = ax;
                    }
                }
            }
            if (dragKeyIdx >= 0) {
                invalidate();
                return true;
            }
            scrubValueFrame(tx, padL, gw);
            return true;
        } else if (action == MotionEvent.ACTION_MOVE) {
            if (dragKeyIdx >= 0 && dragKeyIdx < kfFrame.length && dragKeyAxis >= 0) {
                float newVal = ((midY - ty) / Math.max(1f, halfH)) * cachedMaxAbs;
                src[dragKeyIdx][dragKeyAxis] = newVal;
                invalidate();
                long now = System.currentTimeMillis();
                if (valueListener != null && now - lastEmitMs >= 32) {
                    lastEmitMs = now;
                    valueListener.onValueChanged(kfFrame[dragKeyIdx], getChannelName(), dragKeyAxis, newVal, false);
                }
                return true;
            }
            scrubValueFrame(tx, padL, gw);
            return true;
        } else if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
            if (dragKeyIdx >= 0 && dragKeyIdx < kfFrame.length && dragKeyAxis >= 0) {
                int kf = kfFrame[dragKeyIdx];
                int ax = dragKeyAxis;
                float val = src[dragKeyIdx][ax];
                dragKeyIdx = -1;
                dragKeyAxis = -1;
                invalidate();
                if (valueListener != null) {
                    valueListener.onValueChanged(kf, getChannelName(), ax, val, true);
                }
            }
            return true;
        }
        return true;
    }

    private void scrubValueFrame(float tx, float padL, float gw) {
        float t = clamp((tx - padL) / gw, 0f, 1f);
        int f = Math.max(startFrame, Math.min(totalFrames, Math.round(startFrame + t * (totalFrames - startFrame))));
        if (f != Math.round(currentFrame)) {
            currentFrame = f;
            invalidate();
            if (scrubListener != null) scrubListener.onScrubFrame(f);
        }
    }
}
