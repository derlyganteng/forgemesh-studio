package com.forgemesh.studio;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.view.MotionEvent;
import android.view.View;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;

/**
 * Interactive zero-dependency touch editors for ForgeMesh Studio v5.2.0 VFX Engine:
 *  - NumberSequenceView: Multi-keypoint (t, v) envelope editor for Size / Speed / Opacity.
 *  - ColorSequenceView: Multi-stop ColorRamp gradient bar with draggable color stops.
 *  - FlipbookPreviewView: Live animated Rows x Cols procedural flipbook atlas + active frame.
 *  - VfxNodeGraphView: Blender-style draggable node graph with bezier noodles and tap bypass.
 */
public final class VfxEditorsView {
    private VfxEditorsView() {}

    // =========================================================================
    // 1. NUMBER SEQUENCE EDITOR (Size / Speed / Opacity over particle lifetime)
    // =========================================================================
    public static final class NumberSequenceView extends View {
        public interface OnSequenceChangeListener {
            void onChanged(JSONArray keysJson, boolean commit);
        }

        public static final class KeyPt {
            public float t;
            public float v;
            public KeyPt(float t, float v) { this.t = t; this.v = v; }
        }

        private final List<KeyPt> keys = new ArrayList<>();
        private int selectedIdx = 0;
        private int dragIdx = -1;
        private float maxVal = 2.0f;
        private String label = "Size";
        private OnSequenceChangeListener listener;
        private long lastEmitMs = 0L;
        private final float dp;

        private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint gridPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint fillPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint linePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint ptFill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint ptRing = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint txtPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

        public NumberSequenceView(Context ctx) {
            super(ctx);
            dp = ctx.getResources().getDisplayMetrics().density;
            bgPaint.setColor(0xFF101012);
            gridPaint.setColor(0xFF26262A);
            gridPaint.setStrokeWidth(1f * dp);
            fillPaint.setColor(0x28FFFFFF);
            fillPaint.setStyle(Paint.Style.FILL);
            linePaint.setColor(0xFFFFFFFF);
            linePaint.setStyle(Paint.Style.STROKE);
            linePaint.setStrokeWidth(2.2f * dp);
            linePaint.setStrokeCap(Paint.Cap.ROUND);
            linePaint.setStrokeJoin(Paint.Join.ROUND);
            ptFill.setStyle(Paint.Style.FILL);
            ptRing.setStyle(Paint.Style.STROKE);
            ptRing.setStrokeWidth(1.8f * dp);
            txtPaint.setColor(0xFF9A9AA0);
            txtPaint.setTextSize(9.5f * dp);
            txtPaint.setTypeface(Typeface.MONOSPACE);

            keys.add(new KeyPt(0f, 0.5f));
            keys.add(new KeyPt(0.5f, 1.2f));
            keys.add(new KeyPt(1f, 0.1f));
        }

        public void setOnSequenceChangeListener(OnSequenceChangeListener l) { this.listener = l; }

        public void setChannel(String name, float maxVal) {
            this.label = name;
            this.maxVal = Math.max(1f, maxVal);
            invalidate();
        }

        public void setFromJson(JSONArray arr) {
            if (arr == null || arr.length() == 0) return;
            keys.clear();
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.optJSONObject(i);
                if (o == null) continue;
                keys.add(new KeyPt((float) o.optDouble("t", 0.0), (float) o.optDouble("v", 1.0)));
            }
            sortKeys();
            if (selectedIdx >= keys.size()) selectedIdx = Math.max(0, keys.size() - 1);
            invalidate();
        }

        public void addKeypoint() {
            if (keys.size() >= 8) return;
            int idx = Math.min(selectedIdx, Math.max(0, keys.size() - 2));
            KeyPt a = keys.get(idx);
            KeyPt b = keys.get(Math.min(idx + 1, keys.size() - 1));
            float nt = (a.t + b.t) * 0.5f;
            float nv = (a.v + b.v) * 0.5f;
            if (Math.abs(nt - a.t) < 0.04f) nt = Math.min(0.95f, a.t + 0.15f);
            KeyPt nk = new KeyPt(nt, nv);
            keys.add(nk);
            sortKeys();
            selectedIdx = keys.indexOf(nk);
            emit(true);
            invalidate();
        }

        public void removeSelectedKeypoint() {
            if (keys.size() <= 2) return;
            if (selectedIdx <= 0 || selectedIdx >= keys.size() - 1) return;
            keys.remove(selectedIdx);
            selectedIdx = Math.max(0, selectedIdx - 1);
            emit(true);
            invalidate();
        }

        public void applyPresetShape(String shape) {
            keys.clear();
            if ("ramp".equals(shape)) {
                keys.add(new KeyPt(0f, 0.15f));
                keys.add(new KeyPt(1f, Math.min(maxVal * 0.85f, 1.5f)));
            } else if ("fade".equals(shape)) {
                keys.add(new KeyPt(0f, Math.min(maxVal * 0.85f, 1.0f)));
                keys.add(new KeyPt(0.75f, Math.min(maxVal * 0.5f, 0.6f)));
                keys.add(new KeyPt(1f, 0.0f));
            } else if ("bell".equals(shape)) {
                keys.add(new KeyPt(0f, 0.1f));
                keys.add(new KeyPt(0.45f, Math.min(maxVal * 0.85f, 1.3f)));
                keys.add(new KeyPt(1f, 0.0f));
            } else { // pulse
                keys.add(new KeyPt(0f, 0.2f));
                keys.add(new KeyPt(0.25f, Math.min(maxVal * 0.85f, 1.4f)));
                keys.add(new KeyPt(0.55f, 0.4f));
                keys.add(new KeyPt(0.8f, Math.min(maxVal * 0.75f, 1.1f)));
                keys.add(new KeyPt(1f, 0.0f));
            }
            selectedIdx = 1;
            emit(true);
            invalidate();
        }

        private void sortKeys() {
            Collections.sort(keys, new Comparator<KeyPt>() {
                @Override public int compare(KeyPt a, KeyPt b) {
                    return Float.compare(a.t, b.t);
                }
            });
            if (!keys.isEmpty()) {
                keys.get(0).t = 0f;
                keys.get(keys.size() - 1).t = 1f;
            }
        }

        private JSONArray toJson() {
            JSONArray arr = new JSONArray();
            for (KeyPt k : keys) {
                try {
                    JSONObject o = new JSONObject();
                    o.put("t", Math.round(k.t * 1000f) / 1000.0);
                    o.put("v", Math.round(k.v * 1000f) / 1000.0);
                    arr.put(o);
                } catch (Exception ignored) {}
            }
            return arr;
        }

        private void emit(boolean commit) {
            if (listener == null) return;
            long now = System.currentTimeMillis();
            if (!commit && now - lastEmitMs < 40L) return;
            lastEmitMs = now;
            listener.onChanged(toJson(), commit);
        }

        private float padL() { return 28f * dp; }
        private float padR() { return 12f * dp; }
        private float padT() { return 16f * dp; }
        private float padB() { return 18f * dp; }

        private float tToX(float t) {
            float w = Math.max(1f, getWidth() - padL() - padR());
            return padL() + t * w;
        }

        private float vToY(float v) {
            float h = Math.max(1f, getHeight() - padT() - padB());
            float norm = Math.max(0f, Math.min(1f, v / maxVal));
            return padT() + (1f - norm) * h;
        }

        @Override
        protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float w = getWidth(), h = getHeight();
            RectF bg = new RectF(0, 0, w, h);
            canvas.drawRoundRect(bg, 8f * dp, 8f * dp, bgPaint);

            float l = padL(), r = w - padR(), t = padT(), b = h - padB();
            for (int i = 0; i <= 4; i++) {
                float gy = t + (b - t) * (i / 4f);
                canvas.drawLine(l, gy, r, gy, gridPaint);
                if (i == 0 || i == 2 || i == 4) {
                    float val = maxVal * (1f - i / 4f);
                    canvas.drawText(String.format(Locale.US, "%.1f", val), 4f * dp, gy + 3f * dp, txtPaint);
                }
            }
            for (int i = 0; i <= 4; i++) {
                float gx = l + (r - l) * (i / 4f);
                canvas.drawLine(gx, t, gx, b, gridPaint);
            }

            if (keys.size() >= 2) {
                Path area = new Path();
                Path stroke = new Path();
                for (int i = 0; i < keys.size(); i++) {
                    float px = tToX(keys.get(i).t);
                    float py = vToY(keys.get(i).v);
                    if (i == 0) {
                        area.moveTo(px, b);
                        area.lineTo(px, py);
                        stroke.moveTo(px, py);
                    } else {
                        area.lineTo(px, py);
                        stroke.lineTo(px, py);
                    }
                }
                area.lineTo(tToX(keys.get(keys.size() - 1).t), b);
                area.close();
                canvas.drawPath(area, fillPaint);
                canvas.drawPath(stroke, linePaint);
            }

            for (int i = 0; i < keys.size(); i++) {
                KeyPt k = keys.get(i);
                float px = tToX(k.t);
                float py = vToY(k.v);
                boolean sel = (i == selectedIdx);
                ptFill.setColor(sel ? 0xFFFFFFFF : 0xFF18181B);
                ptRing.setColor(sel ? 0xFF56CCF2 : 0xFFD0D0D8);
                float rad = (sel ? 6.5f : 5.0f) * dp;
                canvas.drawCircle(px, py, rad, ptFill);
                canvas.drawCircle(px, py, rad, ptRing);
            }

            if (selectedIdx >= 0 && selectedIdx < keys.size()) {
                KeyPt sk = keys.get(selectedIdx);
                canvas.drawText(
                    String.format(Locale.US, "%s  t=%.2f  v=%.2f", label, sk.t, sk.v),
                    l, h - 4f * dp, txtPaint
                );
            }
        }

        @Override
        public boolean onTouchEvent(MotionEvent ev) {
            float x = ev.getX(), y = ev.getY();
            float l = padL(), r = getWidth() - padR(), t = padT(), b = getHeight() - padB();
            switch (ev.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    getParent().requestDisallowInterceptTouchEvent(true);
                    dragIdx = -1;
                    float bestD = 26f * dp;
                    for (int i = 0; i < keys.size(); i++) {
                        float dx = x - tToX(keys.get(i).t);
                        float dy = y - vToY(keys.get(i).v);
                        float d = (float) Math.hypot(dx, dy);
                        if (d < bestD) { bestD = d; dragIdx = i; }
                    }
                    if (dragIdx >= 0) {
                        selectedIdx = dragIdx;
                        invalidate();
                        return true;
                    }
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (dragIdx >= 0 && dragIdx < keys.size()) {
                        KeyPt k = keys.get(dragIdx);
                        float nt = Math.max(0f, Math.min(1f, (x - l) / Math.max(1f, r - l)));
                        float nv = Math.max(0f, Math.min(maxVal, (1f - (y - t) / Math.max(1f, b - t)) * maxVal));
                        if (dragIdx == 0) nt = 0f;
                        else if (dragIdx == keys.size() - 1) nt = 1f;
                        else {
                            float minT = keys.get(dragIdx - 1).t + 0.03f;
                            float maxT = keys.get(dragIdx + 1).t - 0.03f;
                            nt = Math.max(minT, Math.min(maxT, nt));
                        }
                        k.t = nt;
                        k.v = nv;
                        emit(false);
                        invalidate();
                        return true;
                    }
                    return true;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    if (dragIdx >= 0) {
                        emit(true);
                        dragIdx = -1;
                    }
                    getParent().requestDisallowInterceptTouchEvent(false);
                    return true;
            }
            return super.onTouchEvent(ev);
        }
    }

    // =========================================================================
    // 2. COLOR SEQUENCE (COLORRAMP) EDITOR
    // =========================================================================
    public static final class ColorSequenceView extends View {
        public interface OnColorSeqListener {
            void onStopSelected(int index, float r, float g, float b);
            void onColorSeqChanged(JSONArray stopsJson, boolean commit);
        }

        public static final class Stop {
            public float t;
            public float r, g, b;
            public Stop(float t, float r, float g, float b) {
                this.t = t; this.r = r; this.g = g; this.b = b;
            }
            public int toColorInt() {
                return Color.rgb(
                    Math.max(0, Math.min(255, Math.round(r * 255f))),
                    Math.max(0, Math.min(255, Math.round(g * 255f))),
                    Math.max(0, Math.min(255, Math.round(b * 255f)))
                );
            }
        }

        private final List<Stop> stops = new ArrayList<>();
        private int selectedIdx = 0;
        private int dragIdx = -1;
        private long lastEmitMs = 0L;
        private OnColorSeqListener listener;
        private final float dp;

        private final Paint barPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint borderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint stopFill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint stopStroke = new Paint(Paint.ANTI_ALIAS_FLAG);

        public ColorSequenceView(Context ctx) {
            super(ctx);
            dp = ctx.getResources().getDisplayMetrics().density;
            borderPaint.setStyle(Paint.Style.STROKE);
            borderPaint.setStrokeWidth(1.2f * dp);
            borderPaint.setColor(0xFF3A3A40);
            stopFill.setStyle(Paint.Style.FILL);
            stopStroke.setStyle(Paint.Style.STROKE);
            stopStroke.setStrokeWidth(1.8f * dp);

            stops.add(new Stop(0f, 1f, 0.95f, 0.55f));
            stops.add(new Stop(0.45f, 1f, 0.42f, 0.08f));
            stops.add(new Stop(1f, 0.25f, 0.05f, 0.02f));
        }

        public void setListener(OnColorSeqListener l) { this.listener = l; }

        public void setFromJson(JSONArray arr) {
            if (arr == null || arr.length() == 0) return;
            stops.clear();
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.optJSONObject(i);
                if (o == null) continue;
                float t = (float) o.optDouble("t", 0.0);
                JSONArray c = o.optJSONArray("c");
                float r = 1f, g = 1f, b = 1f;
                if (c != null && c.length() >= 3) {
                    r = (float) c.optDouble(0, 1.0);
                    g = (float) c.optDouble(1, 1.0);
                    b = (float) c.optDouble(2, 1.0);
                }
                stops.add(new Stop(t, r, g, b));
            }
            sortStops();
            if (selectedIdx >= stops.size()) selectedIdx = Math.max(0, stops.size() - 1);
            invalidate();
        }

        public float[] getSelectedRgb() {
            if (selectedIdx >= 0 && selectedIdx < stops.size()) {
                Stop s = stops.get(selectedIdx);
                return new float[]{s.r, s.g, s.b};
            }
            return new float[]{1f, 1f, 1f};
        }

        public void setSelectedColor(float r, float g, float b, boolean commit) {
            if (selectedIdx < 0 || selectedIdx >= stops.size()) return;
            Stop s = stops.get(selectedIdx);
            s.r = r; s.g = g; s.b = b;
            emit(commit);
            invalidate();
        }

        public void addStop() {
            if (stops.size() >= 6) return;
            int idx = Math.min(selectedIdx, Math.max(0, stops.size() - 2));
            Stop a = stops.get(idx);
            Stop b = stops.get(Math.min(idx + 1, stops.size() - 1));
            Stop ns = new Stop((a.t + b.t) * 0.5f, (a.r + b.r) * 0.5f, (a.g + b.g) * 0.5f, (a.b + b.b) * 0.5f);
            stops.add(ns);
            sortStops();
            selectedIdx = stops.indexOf(ns);
            if (listener != null) listener.onStopSelected(selectedIdx, ns.r, ns.g, ns.b);
            emit(true);
            invalidate();
        }

        public void removeSelectedStop() {
            if (stops.size() <= 2) return;
            if (selectedIdx <= 0 || selectedIdx >= stops.size() - 1) return;
            stops.remove(selectedIdx);
            selectedIdx = Math.max(0, selectedIdx - 1);
            Stop s = stops.get(selectedIdx);
            if (listener != null) listener.onStopSelected(selectedIdx, s.r, s.g, s.b);
            emit(true);
            invalidate();
        }

        public void applyPalette(String name) {
            stops.clear();
            if ("plasma".equals(name)) {
                stops.add(new Stop(0f, 1.0f, 0.92f, 1.0f));
                stops.add(new Stop(0.4f, 0.72f, 0.25f, 1.0f));
                stops.add(new Stop(1f, 0.12f, 0.45f, 1.0f));
            } else if ("ice".equals(name)) {
                stops.add(new Stop(0f, 0.95f, 1.0f, 1.0f));
                stops.add(new Stop(0.5f, 0.40f, 0.85f, 1.0f));
                stops.add(new Stop(1f, 0.10f, 0.25f, 0.75f));
            } else if ("toxic".equals(name)) {
                stops.add(new Stop(0f, 0.88f, 1.0f, 0.35f));
                stops.add(new Stop(0.5f, 0.18f, 0.92f, 0.30f));
                stops.add(new Stop(1f, 0.04f, 0.25f, 0.12f));
            } else if ("gold".equals(name)) {
                stops.add(new Stop(0f, 1.0f, 0.98f, 0.75f));
                stops.add(new Stop(0.5f, 1.0f, 0.72f, 0.18f));
                stops.add(new Stop(1f, 0.55f, 0.25f, 0.05f));
            } else { // fire
                stops.add(new Stop(0f, 1.0f, 0.95f, 0.55f));
                stops.add(new Stop(0.45f, 1.0f, 0.42f, 0.08f));
                stops.add(new Stop(1f, 0.30f, 0.05f, 0.02f));
            }
            selectedIdx = 1;
            Stop s = stops.get(selectedIdx);
            if (listener != null) listener.onStopSelected(selectedIdx, s.r, s.g, s.b);
            emit(true);
            invalidate();
        }

        private void sortStops() {
            Collections.sort(stops, new Comparator<Stop>() {
                @Override public int compare(Stop a, Stop b) { return Float.compare(a.t, b.t); }
            });
        }

        private JSONArray toJson() {
            JSONArray arr = new JSONArray();
            for (Stop s : stops) {
                try {
                    JSONObject o = new JSONObject();
                    o.put("t", Math.round(s.t * 1000f) / 1000.0);
                    JSONArray c = new JSONArray();
                    c.put(Math.round(s.r * 1000f) / 1000.0);
                    c.put(Math.round(s.g * 1000f) / 1000.0);
                    c.put(Math.round(s.b * 1000f) / 1000.0);
                    o.put("c", c);
                    arr.put(o);
                } catch (Exception ignored) {}
            }
            return arr;
        }

        private void emit(boolean commit) {
            if (listener == null) return;
            long now = System.currentTimeMillis();
            if (!commit && now - lastEmitMs < 40L) return;
            lastEmitMs = now;
            listener.onColorSeqChanged(toJson(), commit);
        }

        private float padX() { return 14f * dp; }

        private float tToX(float t) {
            float w = Math.max(1f, getWidth() - 2f * padX());
            return padX() + t * w;
        }

        @Override
        protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float l = padX(), r = getWidth() - padX();
            float barTop = 6f * dp, barBot = 34f * dp;

            if (stops.size() >= 2) {
                int[] cols = new int[stops.size()];
                float[] pos = new float[stops.size()];
                for (int i = 0; i < stops.size(); i++) {
                    cols[i] = stops.get(i).toColorInt();
                    pos[i] = stops.get(i).t;
                }
                barPaint.setShader(new LinearGradient(l, 0, r, 0, cols, pos, Shader.TileMode.CLAMP));
            } else {
                barPaint.setShader(null);
                barPaint.setColor(stops.isEmpty() ? Color.WHITE : stops.get(0).toColorInt());
            }
            RectF bar = new RectF(l, barTop, r, barBot);
            canvas.drawRoundRect(bar, 6f * dp, 6f * dp, barPaint);
            canvas.drawRoundRect(bar, 6f * dp, 6f * dp, borderPaint);

            // Draw stop markers
            float triTop = barBot + 3f * dp;
            float triBot = barBot + 18f * dp;
            float halfW = 7f * dp;
            for (int i = 0; i < stops.size(); i++) {
                Stop s = stops.get(i);
                float sx = tToX(s.t);
                boolean sel = (i == selectedIdx);
                Path p = new Path();
                p.moveTo(sx, triTop);
                p.lineTo(sx - halfW, triBot);
                p.lineTo(sx + halfW, triBot);
                p.close();
                stopFill.setColor(s.toColorInt());
                stopStroke.setColor(sel ? 0xFFFFFFFF : 0xFF707078);
                canvas.drawPath(p, stopFill);
                canvas.drawPath(p, stopStroke);
            }
        }

        @Override
        public boolean onTouchEvent(MotionEvent ev) {
            float x = ev.getX();
            float l = padX(), r = getWidth() - padX();
            switch (ev.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    getParent().requestDisallowInterceptTouchEvent(true);
                    dragIdx = -1;
                    float best = 24f * dp;
                    for (int i = 0; i < stops.size(); i++) {
                        float d = Math.abs(x - tToX(stops.get(i).t));
                        if (d < best) { best = d; dragIdx = i; }
                    }
                    if (dragIdx >= 0) {
                        selectedIdx = dragIdx;
                        Stop s = stops.get(selectedIdx);
                        if (listener != null) listener.onStopSelected(selectedIdx, s.r, s.g, s.b);
                        invalidate();
                    }
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (dragIdx >= 0 && dragIdx < stops.size()) {
                        float nt = Math.max(0f, Math.min(1f, (x - l) / Math.max(1f, r - l)));
                        stops.get(dragIdx).t = nt;
                        Stop moving = stops.get(dragIdx);
                        sortStops();
                        dragIdx = stops.indexOf(moving);
                        selectedIdx = dragIdx;
                        emit(false);
                        invalidate();
                    }
                    return true;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    if (dragIdx >= 0) {
                        emit(true);
                        dragIdx = -1;
                    }
                    getParent().requestDisallowInterceptTouchEvent(false);
                    return true;
            }
            return super.onTouchEvent(ev);
        }
    }

    // =========================================================================
    // 3. ANIMATED PROCEDURAL FLIPBOOK ATLAS PREVIEW
    // =========================================================================
    public static final class FlipbookPreviewView extends View {
        private String style = "Fireball";
        private int rows = 4;
        private int cols = 4;
        private float fps = 16f;
        private final float dp;

        private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint cellBorder = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint activeBorder = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint fxPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint txtPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

        private final Runnable animator = new Runnable() {
            @Override public void run() {
                if (isAttachedToWindow()) {
                    invalidate();
                    postDelayed(this, 45L);
                }
            }
        };

        public FlipbookPreviewView(Context ctx) {
            super(ctx);
            dp = ctx.getResources().getDisplayMetrics().density;
            bgPaint.setColor(0xFF101012);
            cellBorder.setStyle(Paint.Style.STROKE);
            cellBorder.setColor(0xFF28282E);
            cellBorder.setStrokeWidth(1f * dp);
            activeBorder.setStyle(Paint.Style.STROKE);
            activeBorder.setColor(0xFFFFFFFF);
            activeBorder.setStrokeWidth(1.8f * dp);
            txtPaint.setColor(0xFFA0A0A8);
            txtPaint.setTextSize(9.5f * dp);
            txtPaint.setTypeface(Typeface.MONOSPACE);
        }

        public void configure(String style, int rows, int cols, float fps) {
            this.style = style == null ? "Fireball" : style;
            this.rows = Math.max(1, Math.min(8, rows));
            this.cols = Math.max(1, Math.min(8, cols));
            this.fps = Math.max(1f, Math.min(60f, fps));
            invalidate();
        }

        @Override
        protected void onAttachedToWindow() {
            super.onAttachedToWindow();
            removeCallbacks(animator);
            post(animator);
        }

        @Override
        protected void onDetachedFromWindow() {
            removeCallbacks(animator);
            super.onDetachedFromWindow();
        }

        private void drawProceduralSprite(Canvas c, float cx, float cy, float rad, float phase) {
            String st = style.toLowerCase(Locale.US);
            if (st.contains("fire")) {
                float grow = 0.45f + 0.55f * (float) Math.sin(phase * Math.PI);
                fxPaint.setStyle(Paint.Style.FILL);
                fxPaint.setColor(Color.argb(180, 255, 95, 25));
                c.drawCircle(cx, cy - rad * 0.1f * phase, rad * grow, fxPaint);
                fxPaint.setColor(Color.argb(230, 255, 225, 110));
                c.drawCircle(cx, cy + rad * 0.08f, rad * grow * 0.52f, fxPaint);
            } else if (st.contains("smoke")) {
                float grow = 0.45f + 0.50f * phase;
                int a = Math.max(20, Math.round((1f - phase * 0.8f) * 185f));
                fxPaint.setStyle(Paint.Style.FILL);
                fxPaint.setColor(Color.argb(a, 200, 204, 212));
                c.drawCircle(cx - rad * 0.16f, cy, rad * grow * 0.65f, fxPaint);
                c.drawCircle(cx + rad * 0.16f, cy - rad * 0.1f, rad * grow * 0.58f, fxPaint);
            } else if (st.contains("spark")) {
                fxPaint.setStyle(Paint.Style.STROKE);
                fxPaint.setStrokeWidth(Math.max(1.4f, rad * 0.16f));
                fxPaint.setColor(0xFFFFE57F);
                float len = rad * (0.45f + 0.5f * (1f - phase));
                c.drawLine(cx - len, cy, cx + len, cy, fxPaint);
                c.drawLine(cx, cy - len, cx, cy + len, fxPaint);
                fxPaint.setStyle(Paint.Style.FILL);
                fxPaint.setColor(0xFFFFFFFF);
                c.drawCircle(cx, cy, rad * 0.24f, fxPaint);
            } else if (st.contains("ring")) {
                fxPaint.setStyle(Paint.Style.STROKE);
                fxPaint.setStrokeWidth(Math.max(1.5f, rad * 0.18f));
                int a = Math.max(25, Math.round((1f - phase * 0.85f) * 255f));
                fxPaint.setColor(Color.argb(a, 120, 215, 255));
                c.drawCircle(cx, cy, rad * (0.2f + 0.75f * phase), fxPaint);
            } else if (st.contains("bolt")) {
                fxPaint.setStyle(Paint.Style.STROKE);
                fxPaint.setStrokeWidth(Math.max(1.5f, rad * 0.16f));
                fxPaint.setColor(0xFF9BE7FF);
                Path bp = new Path();
                float zig = (float) Math.sin(phase * 18.0) * rad * 0.32f;
                bp.moveTo(cx, cy - rad * 0.85f);
                bp.lineTo(cx + zig, cy - rad * 0.2f);
                bp.lineTo(cx - zig, cy + rad * 0.25f);
                bp.lineTo(cx, cy + rad * 0.85f);
                c.drawPath(bp, fxPaint);
            } else { // SoftGlow
                fxPaint.setStyle(Paint.Style.FILL);
                float pulse = 0.65f + 0.3f * (float) Math.sin(phase * Math.PI);
                fxPaint.setColor(0x55FFFFFF);
                c.drawCircle(cx, cy, rad * pulse, fxPaint);
                fxPaint.setColor(0xEEFFFFFF);
                c.drawCircle(cx, cy, rad * pulse * 0.45f, fxPaint);
            }
        }

        @Override
        protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float w = getWidth(), h = getHeight();
            canvas.drawRoundRect(new RectF(0, 0, w, h), 8f * dp, 8f * dp, bgPaint);

            int total = Math.max(1, rows * cols);
            float tSec = (System.currentTimeMillis() % 60000L) / 1000f;
            int activeFrame = ((int) Math.floor(tSec * fps)) % total;

            float pad = 8f * dp;
            float gridSize = Math.min(h - 2f * pad, w * 0.56f);
            float cw = gridSize / cols;
            float ch = gridSize / rows;

            for (int r = 0; r < rows; r++) {
                for (int c = 0; c < cols; c++) {
                    int idx = r * cols + c;
                    float x0 = pad + c * cw;
                    float y0 = pad + r * ch;
                    float phase = (float) idx / (float) total;
                    drawProceduralSprite(canvas, x0 + cw * 0.5f, y0 + ch * 0.5f, Math.min(cw, ch) * 0.42f, phase);
                    canvas.drawRect(x0, y0, x0 + cw, y0 + ch, idx == activeFrame ? activeBorder : cellBorder);
                }
            }

            // Enlarged live active frame preview on the right
            float px0 = pad + gridSize + 10f * dp;
            float pw = Math.max(40f * dp, w - px0 - pad);
            float ph = h - 22f * dp;
            RectF box = new RectF(px0, pad, px0 + pw, pad + ph);
            canvas.drawRoundRect(box, 6f * dp, 6f * dp, cellBorder);
            float activePhase = (float) activeFrame / (float) total;
            drawProceduralSprite(canvas, box.centerX(), box.centerY(), Math.min(pw, ph) * 0.40f, activePhase);

            canvas.drawText(
                String.format(Locale.US, "%s %dx%d #%d/%d", style, rows, cols, activeFrame + 1, total),
                px0, h - 4f * dp, txtPaint
            );
        }
    }

    // =========================================================================
    // 4. BLENDER-STYLE INTERACTIVE VFX NODE EDITOR
    // =========================================================================
    public static final class VfxNodeGraphView extends View {
        public interface OnNodeActionListener {
            void onToggleNode(int nodeId);
            void onMoveNode(int nodeId, float x, float y);
        }

        public static final class NodeItem {
            public int id;
            public String kind;
            public String title;
            public float x, y;
            public boolean enabled;
            public final List<Integer> inputs = new ArrayList<>();
        }

        private final List<NodeItem> nodes = new ArrayList<>();
        private OnNodeActionListener listener;
        private final float dp;

        private int dragNodeIdx = -1;
        private float downX, downY, origNodeX, origNodeY;
        private boolean movedEnough = false;
        private float panX = 0f, panY = 0f;
        private boolean panning = false;

        private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint dotPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint wirePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint cardPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint headPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint borderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint titlePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint subPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint sockPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

        public VfxNodeGraphView(Context ctx) {
            super(ctx);
            dp = ctx.getResources().getDisplayMetrics().density;
            bgPaint.setColor(0xFF101013);
            dotPaint.setColor(0xFF26262C);
            wirePaint.setStyle(Paint.Style.STROKE);
            wirePaint.setStrokeWidth(2.0f * dp);
            cardPaint.setStyle(Paint.Style.FILL);
            headPaint.setStyle(Paint.Style.FILL);
            borderPaint.setStyle(Paint.Style.STROKE);
            borderPaint.setStrokeWidth(1.2f * dp);
            titlePaint.setColor(0xFFFFFFFF);
            titlePaint.setTextSize(9.5f * dp);
            titlePaint.setTypeface(Typeface.MONOSPACE);
            subPaint.setColor(0xFFA0A0AA);
            subPaint.setTextSize(8.2f * dp);
            subPaint.setTypeface(Typeface.MONOSPACE);
            sockPaint.setStyle(Paint.Style.FILL);
        }

        public void setListener(OnNodeActionListener l) { this.listener = l; }

        public void setFromJson(JSONArray arr) {
            if (arr == null) return;
            nodes.clear();
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.optJSONObject(i);
                if (o == null) continue;
                NodeItem n = new NodeItem();
                n.id = o.optInt("id", i + 1);
                n.kind = o.optString("kind", "Node");
                n.title = o.optString("title", n.kind);
                n.x = (float) o.optDouble("x", 20 + i * 90);
                n.y = (float) o.optDouble("y", 30);
                n.enabled = o.optBoolean("enabled", true);
                JSONArray ins = o.optJSONArray("inputs");
                if (ins != null) {
                    for (int j = 0; j < ins.length(); j++) n.inputs.add(ins.optInt(j));
                }
                nodes.add(n);
            }
            invalidate();
        }

        private float nodeW() { return 118f * dp; }
        private float nodeH() { return 54f * dp; }

        private int headerColorFor(String kind, boolean enabled) {
            if (!enabled) return 0xFF2E2E34;
            String k = kind.toLowerCase(Locale.US);
            if (k.contains("emit")) return 0xFF8A3B12;
            if (k.contains("num")) return 0xFF28557A;
            if (k.contains("color")) return 0xFF6B2D7A;
            if (k.contains("force")) return 0xFF1F6E54;
            if (k.contains("flip")) return 0xFF7A6318;
            if (k.contains("comp")) return 0xFF3E458A;
            return 0xFF45454E;
        }

        private NodeItem findById(int id) {
            for (NodeItem n : nodes) if (n.id == id) return n;
            return null;
        }

        @Override
        protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float w = getWidth(), h = getHeight();
            canvas.drawRoundRect(new RectF(0, 0, w, h), 8f * dp, 8f * dp, bgPaint);

            // Subtle dot grid
            float step = 18f * dp;
            float ox = ((panX % step) + step) % step;
            float oy = ((panY % step) + step) % step;
            for (float gx = ox; gx < w; gx += step) {
                for (float gy = oy; gy < h; gy += step) {
                    canvas.drawCircle(gx, gy, 1.0f * dp, dotPaint);
                }
            }

            canvas.save();
            canvas.translate(panX, panY);
            float nw = nodeW(), nh = nodeH();

            // 1. Draw cubic-bezier wires (noodles)
            for (NodeItem dst : nodes) {
                for (int i = 0; i < dst.inputs.size(); i++) {
                    NodeItem src = findById(dst.inputs.get(i));
                    if (src == null) continue;
                    float sx = src.x * dp + nw;
                    float sy = src.y * dp + nh * 0.62f;
                    float dx = dst.x * dp;
                    float dy = dst.y * dp + nh * (0.48f + i * 0.24f);
                    float ctrl = Math.max(24f * dp, Math.abs(dx - sx) * 0.45f);
                    Path wire = new Path();
                    wire.moveTo(sx, sy);
                    wire.cubicTo(sx + ctrl, sy, dx - ctrl, dy, dx, dy);
                    wirePaint.setColor((src.enabled && dst.enabled) ? 0xFFD4D4DC : 0xFF44444C);
                    canvas.drawPath(wire, wirePaint);
                }
            }

            // 2. Draw node cards
            for (NodeItem n : nodes) {
                float nx = n.x * dp, ny = n.y * dp;
                RectF r = new RectF(nx, ny, nx + nw, ny + nh);
                cardPaint.setColor(n.enabled ? 0xFF1A1A1F : 0xFF141417);
                borderPaint.setColor(n.enabled ? 0xFF4E4E58 : 0xFF2B2B30);
                canvas.drawRoundRect(r, 6f * dp, 6f * dp, cardPaint);

                RectF hdr = new RectF(nx, ny, nx + nw, ny + 18f * dp);
                headPaint.setColor(headerColorFor(n.kind, n.enabled));
                canvas.drawRoundRect(hdr, 6f * dp, 6f * dp, headPaint);
                canvas.drawRect(nx, ny + 12f * dp, nx + nw, ny + 18f * dp, headPaint);

                canvas.drawRoundRect(r, 6f * dp, 6f * dp, borderPaint);

                titlePaint.setColor(n.enabled ? 0xFFFFFFFF : 0xFF7A7A84);
                canvas.drawText(n.title, nx + 7f * dp, ny + 12.5f * dp, titlePaint);
                subPaint.setColor(n.enabled ? 0xFFB8E986 : 0xFF70707A);
                canvas.drawText(n.enabled ? "● ACTIVE  (tap bypass)" : "○ BYPASSED (tap on)", nx + 7f * dp, ny + 36f * dp, subPaint);

                // Input & output sockets
                sockPaint.setColor(0xFF56CCF2);
                for (int i = 0; i < n.inputs.size(); i++) {
                    canvas.drawCircle(nx, ny + nh * (0.48f + i * 0.24f), 3.8f * dp, sockPaint);
                }
                sockPaint.setColor(0xFFFFC145);
                canvas.drawCircle(nx + nw, ny + nh * 0.62f, 3.8f * dp, sockPaint);
            }
            canvas.restore();
        }

        @Override
        public boolean onTouchEvent(MotionEvent ev) {
            float x = ev.getX(), y = ev.getY();
            float nw = nodeW(), nh = nodeH();
            switch (ev.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    getParent().requestDisallowInterceptTouchEvent(true);
                    downX = x; downY = y;
                    movedEnough = false;
                    dragNodeIdx = -1;
                    panning = false;
                    float wx = x - panX, wy = y - panY;
                    for (int i = nodes.size() - 1; i >= 0; i--) {
                        NodeItem n = nodes.get(i);
                        float nx = n.x * dp, ny = n.y * dp;
                        if (wx >= nx && wx <= nx + nw && wy >= ny && wy <= ny + nh) {
                            dragNodeIdx = i;
                            origNodeX = n.x;
                            origNodeY = n.y;
                            break;
                        }
                    }
                    if (dragNodeIdx < 0) {
                        panning = true;
                        origNodeX = panX;
                        origNodeY = panY;
                    }
                    return true;
                case MotionEvent.ACTION_MOVE:
                    float dx = x - downX, dy = y - downY;
                    if (Math.hypot(dx, dy) > 6f * dp) movedEnough = true;
                    if (dragNodeIdx >= 0 && dragNodeIdx < nodes.size()) {
                        NodeItem n = nodes.get(dragNodeIdx);
                        n.x = Math.max(4f, origNodeX + dx / dp);
                        n.y = Math.max(4f, origNodeY + dy / dp);
                        invalidate();
                    } else if (panning) {
                        panX = Math.max(-420f * dp, Math.min(80f * dp, origNodeX + dx));
                        panY = Math.max(-180f * dp, Math.min(80f * dp, origNodeY + dy));
                        invalidate();
                    }
                    return true;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    if (dragNodeIdx >= 0 && dragNodeIdx < nodes.size()) {
                        NodeItem n = nodes.get(dragNodeIdx);
                        if (!movedEnough) {
                            n.enabled = !n.enabled;
                            if (listener != null) listener.onToggleNode(n.id);
                        } else {
                            if (listener != null) listener.onMoveNode(n.id, n.x, n.y);
                        }
                        invalidate();
                    }
                    dragNodeIdx = -1;
                    panning = false;
                    getParent().requestDisallowInterceptTouchEvent(false);
                    return true;
            }
            return super.onTouchEvent(ev);
        }
    }
}
