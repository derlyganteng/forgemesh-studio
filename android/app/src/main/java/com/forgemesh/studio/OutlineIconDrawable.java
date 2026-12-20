package com.forgemesh.studio;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;

/**
 * Apple SF-Symbols-Caliber Monochrome Vector Icon System (v2.3.0):
 * - Normalized 24x24 optical keyline grid (2.5u margin, 19x19u live area, (12,12) optical center).
 * - Proportional stroke weight (1.75u in 24u space, clamped cleanly for crisp rendering at 14dp–24dp).
 * - Rounded caps, rounded joins, smooth cubic Beziers, rounded rects (2.2u–2.8u), and solid micro-accents.
 * - Distinct, unmistakable silhouette for every tool in ForgeMesh Studio.
 */
public class OutlineIconDrawable extends Drawable {
    private final String key;
    private final Paint stroke;
    private final Paint fill;
    private final Paint subtle;

    public OutlineIconDrawable(Context ctx, String key, boolean active) {
        this(ctx, key, active ? Color.WHITE : Color.parseColor("#B4BAC4"));
    }

    public OutlineIconDrawable(Context ctx, String key, int color) {
        this.key = key;
        this.stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
        this.stroke.setStyle(Paint.Style.STROKE);
        this.stroke.setStrokeCap(Paint.Cap.ROUND);
        this.stroke.setStrokeJoin(Paint.Join.ROUND);
        this.stroke.setColor(color);

        this.fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        this.fill.setStyle(Paint.Style.FILL);
        this.fill.setColor(color);

        this.subtle = new Paint(Paint.ANTI_ALIAS_FLAG);
        this.subtle.setStyle(Paint.Style.STROKE);
        this.subtle.setStrokeCap(Paint.Cap.ROUND);
        this.subtle.setStrokeJoin(Paint.Join.ROUND);
        this.subtle.setColor(Color.argb(120, Color.red(color), Color.green(color), Color.blue(color)));
    }

    private static RectF rf(float l, float t, float r, float b) {
        return new RectF(l, t, r, b);
    }

    @Override
    public void draw(Canvas c) {
        Rect b = getBounds();
        float size = Math.min(b.width(), b.height());
        if (size <= 0f) return;

        float scale = size / 24f;
        float ox = b.left + (b.width() - size) * 0.5f;
        float oy = b.top + (b.height() - size) * 0.5f;

        // Optically calibrated SF-style stroke weight (1.78u in 24u grid)
        stroke.setStrokeWidth(1.78f);
        subtle.setStrokeWidth(1.55f);

        c.save();
        c.translate(ox, oy);
        c.scale(scale, scale);

        drawSymbol(c, key);

        c.restore();
    }

    private void drawSymbol(Canvas c, String k) {
        if ("settings".equals(k)) {
            // Precision monochrome 8-tooth studio gear
            c.drawCircle(12.0f, 12.0f, 3.2f, stroke);
            Path gear = new Path();
            for (int i = 0; i < 8; i++) {
                double a0 = Math.toRadians(i * 45.0 - 11.0);
                double a1 = Math.toRadians(i * 45.0 - 6.0);
                double a2 = Math.toRadians(i * 45.0 + 6.0);
                double a3 = Math.toRadians(i * 45.0 + 11.0);
                float rIn = 6.5f;
                float rOut = 9.4f;
                float x0 = 12.0f + (float) Math.cos(a0) * rIn;
                float y0 = 12.0f + (float) Math.sin(a0) * rIn;
                float x1 = 12.0f + (float) Math.cos(a1) * rOut;
                float y1 = 12.0f + (float) Math.sin(a1) * rOut;
                float x2 = 12.0f + (float) Math.cos(a2) * rOut;
                float y2 = 12.0f + (float) Math.sin(a2) * rOut;
                float x3 = 12.0f + (float) Math.cos(a3) * rIn;
                float y3 = 12.0f + (float) Math.sin(a3) * rIn;
                if (i == 0) gear.moveTo(x0, y0);
                else gear.lineTo(x0, y0);
                gear.lineTo(x1, y1);
                gear.lineTo(x2, y2);
                gear.lineTo(x3, y3);
            }
            gear.close();
            c.drawPath(gear, stroke);
        } else if ("graph".equals(k)) {
            // Blender F-Curve Bezier Graph icon
            c.drawLine(3.8f, 19.6f, 20.2f, 19.6f, subtle);
            c.drawLine(3.8f, 4.4f, 3.8f, 19.6f, subtle);
            Path bez = new Path();
            bez.moveTo(4.6f, 17.6f);
            bez.cubicTo(9.4f, 17.6f, 10.2f, 6.2f, 19.4f, 6.2f);
            c.drawPath(bez, stroke);
            c.drawCircle(4.6f, 17.6f, 1.5f, fill);
            c.drawCircle(19.4f, 6.2f, 1.5f, fill);
        } else if ("bone_ik_reach".equals(k)) {
            // 2-Bone IK chain reaching target crosshair
            c.drawLine(4.6f, 19.2f, 10.6f, 10.4f, stroke);
            c.drawLine(10.6f, 10.4f, 17.8f, 7.6f, stroke);
            c.drawCircle(4.6f, 19.2f, 1.4f, fill);
            c.drawCircle(10.6f, 10.4f, 1.5f, fill);
            c.drawCircle(18.2f, 7.4f, 2.4f, subtle);
            c.drawCircle(18.2f, 7.4f, 1.0f, fill);
        } else if ("knife".equals(k)) {
            // Apple SF-calibrated precision knife blade + subtle cut line
            Path blade = new Path();
            blade.moveTo(4.2f, 19.6f);
            blade.lineTo(14.8f, 9.0f);
            blade.lineTo(18.6f, 5.2f);
            blade.lineTo(19.8f, 6.4f);
            blade.lineTo(16.2f, 11.4f);
            blade.lineTo(9.8f, 17.8f);
            blade.close();
            c.drawPath(blade, stroke);
            c.drawLine(12.2f, 11.6f, 15.0f, 14.4f, stroke);
            c.drawLine(4.0f, 20.2f, 8.6f, 20.2f, subtle);
            c.drawCircle(4.2f, 19.6f, 1.1f, fill);
        } else if ("knife_confirm".equals(k)) {
            // Bold Apple SF checkmark for Cut ✓ confirmation
            Path chk = new Path();
            chk.moveTo(4.8f, 12.6f);
            chk.lineTo(9.8f, 17.6f);
            chk.lineTo(19.4f, 6.8f);
            c.drawPath(chk, stroke);
        } else if ("mode_uv".equals(k) || "uv_pack".equals(k)) {
            // Unfolded UV [0..1] tile with packed islands
            c.drawRoundRect(rf(3.4f, 3.4f, 20.6f, 20.6f), 2.6f, 2.6f, stroke);
            c.drawRoundRect(rf(5.8f, 5.8f, 12.2f, 12.2f), 1.0f, 1.0f, subtle);
            c.drawRoundRect(rf(14.0f, 5.8f, 18.2f, 14.0f), 1.0f, 1.0f, subtle);
            c.drawRoundRect(rf(5.8f, 14.2f, 12.2f, 18.2f), 1.0f, 1.0f, subtle);
            c.drawCircle(16.1f, 16.5f, 1.3f, fill);
        } else if ("uv_smart".equals(k)) {
            // 6-face Box UV Atlas
            c.drawRoundRect(rf(3.4f, 5.2f, 20.6f, 18.8f), 2.2f, 2.2f, stroke);
            c.drawLine(9.1f, 5.2f, 9.1f, 18.8f, subtle);
            c.drawLine(14.9f, 5.2f, 14.9f, 18.8f, subtle);
            c.drawLine(3.4f, 12.0f, 20.6f, 12.0f, subtle);
        } else if ("uv_planar".equals(k)) {
            // Planar projection rectangle + projection ray
            Path p = new Path();
            p.moveTo(4.2f, 8.2f); p.lineTo(15.6f, 5.2f); p.lineTo(19.8f, 15.8f); p.lineTo(8.4f, 18.8f); p.close();
            c.drawPath(p, stroke);
            c.drawLine(4.2f, 4.2f, 8.2f, 8.2f, subtle);
            c.drawCircle(12.0f, 12.0f, 1.5f, fill);
        } else if ("uv_cyl".equals(k)) {
            // Cylindrical UV unwrap
            c.drawOval(rf(5.2f, 3.8f, 18.8f, 8.2f), stroke);
            c.drawLine(5.2f, 6.0f, 5.2f, 18.0f, stroke);
            c.drawLine(18.8f, 6.0f, 18.8f, 18.0f, stroke);
            c.drawArc(rf(5.2f, 15.8f, 18.8f, 20.2f), 0f, 180f, false, stroke);
            c.drawLine(12.0f, 8.2f, 12.0f, 20.0f, subtle);
        } else if ("uv_sphere".equals(k)) {
            // Spherical UV unwrap
            c.drawCircle(12.0f, 12.0f, 8.4f, stroke);
            c.drawOval(rf(8.2f, 3.6f, 15.8f, 20.4f), subtle);
            c.drawLine(3.8f, 12.0f, 20.2f, 12.0f, subtle);
        } else if ("uv_rot_90".equals(k)) {
            // Rotate UV 90 deg
            c.drawArc(rf(4.4f, 4.4f, 19.6f, 19.6f), -70f, 250f, false, stroke);
            c.drawLine(15.2f, 4.6f, 18.8f, 7.0f, stroke);
            c.drawLine(15.2f, 4.6f, 14.0f, 8.6f, stroke);
            c.drawRect(rf(9.4f, 9.4f, 14.6f, 14.6f), subtle);
        } else if ("uv_flip_u".equals(k)) {
            // Flip U horizontally
            c.drawLine(12.0f, 3.6f, 12.0f, 20.4f, subtle);
            Path l = new Path();
            l.moveTo(9.4f, 6.4f); l.lineTo(4.2f, 12.0f); l.lineTo(9.4f, 17.6f); l.close();
            c.drawPath(l, stroke);
            Path r = new Path();
            r.moveTo(14.6f, 6.4f); r.lineTo(19.8f, 12.0f); r.lineTo(14.6f, 17.6f); r.close();
            c.drawPath(r, fill);
        } else if ("uv_checker".equals(k)) {
            // 2x2 UV Checkerboard
            c.drawRoundRect(rf(3.6f, 3.6f, 20.4f, 20.4f), 2.4f, 2.4f, stroke);
            c.drawRect(rf(4.4f, 4.4f, 12.0f, 12.0f), fill);
            c.drawRect(rf(12.0f, 12.0f, 19.6f, 19.6f), fill);
        } else if ("retopo_decimate".equals(k)) {
            // Decimate: triangle simplification
            Path tri = new Path();
            tri.moveTo(12.0f, 4.0f); tri.lineTo(20.0f, 19.2f); tri.lineTo(4.0f, 19.2f); tri.close();
            c.drawPath(tri, stroke);
            c.drawLine(8.0f, 11.6f, 16.0f, 11.6f, subtle);
            c.drawCircle(12.0f, 4.0f, 1.5f, fill);
            c.drawCircle(4.0f, 19.2f, 1.5f, fill);
            c.drawCircle(20.0f, 19.2f, 1.5f, fill);
        } else if ("retopo_quad".equals(k)) {
            // Tris -> Quads clean quad frame
            c.drawRoundRect(rf(4.2f, 4.2f, 19.8f, 19.8f), 2.0f, 2.0f, stroke);
            c.drawLine(4.6f, 19.4f, 19.4f, 4.6f, subtle);
            c.drawCircle(4.6f, 4.6f, 1.5f, fill);
            c.drawCircle(19.4f, 4.6f, 1.5f, fill);
            c.drawCircle(4.6f, 19.4f, 1.5f, fill);
            c.drawCircle(19.4f, 19.4f, 1.5f, fill);
        } else if ("retopo_remesh".equals(k)) {
            // Uniform 3x3 Quad Remesh grid
            c.drawRoundRect(rf(3.6f, 3.6f, 20.4f, 20.4f), 2.2f, 2.2f, stroke);
            c.drawLine(9.2f, 3.6f, 9.2f, 20.4f, subtle);
            c.drawLine(14.8f, 3.6f, 14.8f, 20.4f, subtle);
            c.drawLine(3.6f, 9.2f, 20.4f, 9.2f, subtle);
            c.drawLine(3.6f, 14.8f, 20.4f, 14.8f, subtle);
        } else if ("retopo_relax".equals(k)) {
            // Relaxed organic edge flow curves
            Path w1 = new Path();
            w1.moveTo(3.8f, 8.4f); w1.quadTo(8.0f, 4.8f, 12.0f, 8.4f); w1.quadTo(16.0f, 12.0f, 20.2f, 8.4f);
            c.drawPath(w1, stroke);
            Path w2 = new Path();
            w2.moveTo(3.8f, 15.6f); w2.quadTo(8.0f, 12.0f, 12.0f, 15.6f); w2.quadTo(16.0f, 19.2f, 20.2f, 15.6f);
            c.drawPath(w2, stroke);
        } else if ("retopo_weld".equals(k)) {
            // Merge by distance (two vertices -> center)
            c.drawCircle(12.0f, 12.0f, 2.4f, fill);
            c.drawLine(4.0f, 12.0f, 8.6f, 12.0f, stroke);
            c.drawLine(15.4f, 12.0f, 20.0f, 12.0f, stroke);
            c.drawCircle(4.0f, 12.0f, 1.3f, subtle);
            c.drawCircle(20.0f, 12.0f, 1.3f, subtle);
        } else if ("undo".equals(k)) {
            // SF arrow.uturn.backward
            Path p = new Path();
            p.moveTo(4.2f, 9.2f);
            p.lineTo(14.6f, 9.2f);
            p.arcTo(rf(9.4f, 9.2f, 19.8f, 19.6f), -90f, 180f, false);
            p.lineTo(9.0f, 19.6f);
            c.drawPath(p, stroke);
            c.drawLine(4.2f, 9.2f, 8.2f, 5.2f, stroke);
            c.drawLine(4.2f, 9.2f, 8.2f, 13.2f, stroke);
        } else if ("redo".equals(k)) {
            // SF arrow.uturn.forward
            Path p = new Path();
            p.moveTo(19.8f, 9.2f);
            p.lineTo(9.4f, 9.2f);
            p.arcTo(rf(4.2f, 9.2f, 14.6f, 19.6f), -90f, -180f, false);
            p.lineTo(15.0f, 19.6f);
            c.drawPath(p, stroke);
            c.drawLine(19.8f, 9.2f, 15.8f, 5.2f, stroke);
            c.drawLine(19.8f, 9.2f, 15.8f, 13.2f, stroke);
        } else if ("grip".equals(k)) {
            // Tactile 2x3 solid drag dots
            float[] xs = {9.0f, 15.0f};
            float[] ys = {6.5f, 12.0f, 17.5f};
            for (float y : ys) {
                for (float x : xs) {
                    c.drawCircle(x, y, 1.35f, fill);
                }
            }
        } else if ("dock".equals(k)) {
            // SF dock.rectangle
            c.drawRoundRect(rf(3.2f, 4.4f, 20.8f, 19.6f), 2.8f, 2.8f, stroke);
            c.drawLine(3.6f, 14.8f, 20.4f, 14.8f, stroke);
            c.drawLine(8.8f, 17.2f, 15.2f, 17.2f, subtle);
        } else if ("collapse".equals(k)) {
            c.drawLine(5.5f, 12.0f, 18.5f, 12.0f, stroke);
        } else if ("expand".equals(k)) {
            c.drawRoundRect(rf(5.0f, 5.0f, 19.0f, 19.0f), 2.6f, 2.6f, stroke);
        } else if ("close".equals(k)) {
            c.drawLine(6.2f, 6.2f, 17.8f, 17.8f, stroke);
            c.drawLine(17.8f, 6.2f, 6.2f, 17.8f, stroke);
        } else if ("plus".equals(k)) {
            c.drawLine(12.0f, 5.0f, 12.0f, 19.0f, stroke);
            c.drawLine(5.0f, 12.0f, 19.0f, 12.0f, stroke);
        } else if ("minus".equals(k)) {
            c.drawLine(5.2f, 12.0f, 18.8f, 12.0f, stroke);
        } else if ("menu".equals(k)) {
            c.drawLine(4.2f, 6.6f, 19.8f, 6.6f, stroke);
            c.drawLine(4.2f, 12.0f, 19.8f, 12.0f, stroke);
            c.drawLine(4.2f, 17.4f, 19.8f, 17.4f, stroke);
        } else if ("file".equals(k) || "open".equals(k)) {
            // macOS rounded folder
            Path p = new Path();
            p.moveTo(3.2f, 7.6f);
            p.quadTo(3.2f, 5.4f, 5.4f, 5.4f);
            p.lineTo(9.4f, 5.4f);
            p.lineTo(11.4f, 7.8f);
            p.lineTo(18.6f, 7.8f);
            p.quadTo(20.8f, 7.8f, 20.8f, 10.0f);
            p.lineTo(20.8f, 16.8f);
            p.quadTo(20.8f, 19.0f, 18.6f, 19.0f);
            p.lineTo(5.4f, 19.0f);
            p.quadTo(3.2f, 19.0f, 3.2f, 16.8f);
            p.close();
            c.drawPath(p, stroke);
        } else if ("edit".equals(k)) {
            // SF slider.horizontal.3
            c.drawLine(3.8f, 7.0f, 8.2f, 7.0f, stroke);
            c.drawLine(12.8f, 7.0f, 20.2f, 7.0f, stroke);
            c.drawCircle(10.5f, 7.0f, 2.2f, stroke);

            c.drawLine(3.8f, 12.0f, 13.8f, 12.0f, stroke);
            c.drawLine(18.4f, 12.0f, 20.2f, 12.0f, stroke);
            c.drawCircle(16.1f, 12.0f, 2.2f, stroke);

            c.drawLine(3.8f, 17.0f, 6.2f, 17.0f, stroke);
            c.drawLine(10.8f, 17.0f, 20.2f, 17.0f, stroke);
            c.drawCircle(8.5f, 17.0f, 2.2f, stroke);
        } else if ("mod".equals(k) || "cad_gear".equals(k) || "mode_cad".equals(k)) {
            // True Apple SF gearshape (8-tooth precision profile + center bore)
            c.drawCircle(12.0f, 12.0f, 3.0f, stroke);
            Path g = new Path();
            int teeth = 8;
            float rIn = 6.2f, rOut = 8.9f;
            for (int i = 0; i < teeth; i++) {
                double base = i * (2.0 * Math.PI / teeth);
                double a0 = base - 0.19;
                double a1 = base - 0.11;
                double a2 = base + 0.11;
                double a3 = base + 0.19;
                float x0 = 12.0f + (float) Math.cos(a0) * rIn;
                float y0 = 12.0f + (float) Math.sin(a0) * rIn;
                float x1 = 12.0f + (float) Math.cos(a1) * rOut;
                float y1 = 12.0f + (float) Math.sin(a1) * rOut;
                float x2 = 12.0f + (float) Math.cos(a2) * rOut;
                float y2 = 12.0f + (float) Math.sin(a2) * rOut;
                float x3 = 12.0f + (float) Math.cos(a3) * rIn;
                float y3 = 12.0f + (float) Math.sin(a3) * rIn;
                if (i == 0) g.moveTo(x0, y0); else g.lineTo(x0, y0);
                g.lineTo(x1, y1);
                g.lineTo(x2, y2);
                g.lineTo(x3, y3);
            }
            g.close();
            c.drawPath(g, stroke);
        } else if ("view".equals(k) || "eye_on".equals(k) || "eye_off".equals(k)) {
            // SF eye / eye.slash
            Path p = new Path();
            p.moveTo(2.8f, 12.0f);
            p.cubicTo(5.6f, 6.6f, 18.4f, 6.6f, 21.2f, 12.0f);
            p.cubicTo(18.4f, 17.4f, 5.6f, 17.4f, 2.8f, 12.0f);
            p.close();
            c.drawPath(p, stroke);
            c.drawCircle(12.0f, 12.0f, 3.1f, stroke);
            c.drawCircle(12.0f, 12.0f, 1.15f, fill);
            if ("eye_off".equals(k)) {
                c.drawLine(4.4f, 19.6f, 19.6f, 4.4f, stroke);
            }
        } else if ("explorer".equals(k)) {
            // macOS Scene Outliner hierarchy tree
            c.drawRoundRect(rf(3.6f, 4.0f, 8.8f, 8.8f), 1.3f, 1.3f, stroke);
            c.drawLine(11.6f, 6.4f, 20.4f, 6.4f, stroke);
            c.drawLine(6.2f, 9.0f, 6.2f, 18.0f, subtle);
            c.drawLine(6.2f, 12.5f, 9.6f, 12.5f, subtle);
            c.drawLine(6.2f, 18.0f, 9.6f, 18.0f, subtle);
            c.drawLine(12.2f, 12.5f, 20.4f, 12.5f, stroke);
            c.drawLine(12.2f, 18.0f, 18.2f, 18.0f, stroke);
        } else if ("rename".equals(k)) {
            // Apple Pencil outline
            Path p = new Path();
            p.moveTo(15.6f, 4.4f);
            p.lineTo(19.6f, 8.4f);
            p.lineTo(8.8f, 19.2f);
            p.lineTo(4.4f, 19.6f);
            p.lineTo(4.8f, 15.2f);
            p.close();
            c.drawPath(p, stroke);
            c.drawLine(13.2f, 6.8f, 17.2f, 10.8f, subtle);
        } else if ("mode_animate".equals(k)) {
            // SF film / clapperboard
            c.drawRoundRect(rf(3.4f, 4.6f, 20.6f, 19.4f), 2.6f, 2.6f, stroke);
            c.drawLine(3.6f, 9.4f, 20.4f, 9.4f, stroke);
            c.drawLine(8.4f, 4.8f, 6.6f, 9.2f, stroke);
            c.drawLine(14.4f, 4.8f, 12.6f, 9.2f, stroke);
            // Tiny centered play triangle inside clapper
            Path tri = new Path();
            tri.moveTo(10.6f, 12.0f);
            tri.lineTo(15.0f, 14.4f);
            tri.lineTo(10.6f, 16.8f);
            tri.close();
            c.drawPath(tri, fill);
        } else if ("timeline".equals(k)) {
            // Scrubber bar + refined playhead + keyframe diamonds
            c.drawLine(3.4f, 14.4f, 20.6f, 14.4f, subtle);
            c.drawLine(12.0f, 5.2f, 12.0f, 19.2f, stroke);
            Path head = new Path();
            head.moveTo(9.8f, 4.4f);
            head.lineTo(14.2f, 4.4f);
            head.lineTo(12.0f, 7.2f);
            head.close();
            c.drawPath(head, fill);
            drawDiamondFill(c, 6.4f, 14.4f, 1.9f);
            drawDiamondFill(c, 17.6f, 14.4f, 1.9f);
        } else if ("presets".equals(k)) {
            // SF sparkles (primary 4-point star + secondary star)
            drawSparkle(c, 10.2f, 13.0f, 7.0f, true);
            drawSparkle(c, 18.0f, 6.2f, 3.2f, false);
        } else if ("fps".equals(k)) {
            // SF timer / stopwatch
            c.drawCircle(12.0f, 13.2f, 7.2f, stroke);
            c.drawLine(9.8f, 3.6f, 14.2f, 3.6f, stroke);
            c.drawLine(12.0f, 13.2f, 12.0f, 8.8f, stroke);
            c.drawLine(12.0f, 13.2f, 15.4f, 14.8f, stroke);
            c.drawCircle(12.0f, 13.2f, 1.1f, fill);
        } else if ("anim_play".equals(k) || "rig_play".equals(k)) {
            // Optically right-shifted rounded play triangle
            Path p = new Path();
            p.moveTo(7.2f, 5.4f);
            p.lineTo(19.0f, 12.0f);
            p.lineTo(7.2f, 18.6f);
            p.close();
            c.drawPath(p, stroke);
        } else if ("anim_pause".equals(k)) {
            c.drawRoundRect(rf(6.4f, 5.2f, 10.2f, 18.8f), 1.4f, 1.4f, stroke);
            c.drawRoundRect(rf(13.8f, 5.2f, 17.6f, 18.8f), 1.4f, 1.4f, stroke);
        } else if ("anim_stop".equals(k)) {
            c.drawRoundRect(rf(6.0f, 6.0f, 18.0f, 18.0f), 2.4f, 2.4f, stroke);
        } else if ("anim_key_prev".equals(k)) {
            c.drawLine(6.0f, 6.0f, 6.0f, 18.0f, stroke);
            Path p = new Path();
            p.moveTo(18.0f, 6.2f);
            p.lineTo(9.4f, 12.0f);
            p.lineTo(18.0f, 17.8f);
            p.close();
            c.drawPath(p, stroke);
        } else if ("anim_key_next".equals(k)) {
            c.drawLine(18.0f, 6.0f, 18.0f, 18.0f, stroke);
            Path p = new Path();
            p.moveTo(6.0f, 6.2f);
            p.lineTo(14.6f, 12.0f);
            p.lineTo(6.0f, 17.8f);
            p.close();
            c.drawPath(p, stroke);
        } else if ("anim_auto_key".equals(k)) {
            // SF record.circle
            c.drawCircle(12.0f, 12.0f, 8.2f, stroke);
            c.drawCircle(12.0f, 12.0f, 3.6f, fill);
        } else if ("anim_key_insert".equals(k)) {
            // Keyframe diamond with '+' inside
            drawDiamondStroke(c, 12.0f, 12.0f, 8.4f);
            c.drawLine(12.0f, 9.2f, 12.0f, 14.8f, stroke);
            c.drawLine(9.2f, 12.0f, 14.8f, 12.0f, stroke);
        } else if ("anim_key_delete".equals(k)) {
            // Keyframe diamond with '−' inside
            drawDiamondStroke(c, 12.0f, 12.0f, 8.4f);
            c.drawLine(9.0f, 12.0f, 15.0f, 12.0f, stroke);
        } else if ("anim_cam_key".equals(k)) {
            // SF video + keyframe dot
            c.drawRoundRect(rf(3.2f, 6.6f, 15.0f, 17.4f), 2.4f, 2.4f, stroke);
            Path lens = new Path();
            lens.moveTo(15.2f, 10.2f);
            lens.lineTo(20.6f, 7.2f);
            lens.lineTo(20.6f, 16.8f);
            lens.lineTo(15.2f, 13.8f);
            c.drawPath(lens, stroke);
            drawDiamondFill(c, 9.1f, 12.0f, 2.0f);
        } else if ("anim_cam_track".equals(k)) {
            // Cinema camera on orbital motion path
            c.drawRoundRect(rf(4.0f, 4.8f, 13.6f, 12.4f), 2.0f, 2.0f, stroke);
            Path lens = new Path();
            lens.moveTo(13.8f, 7.2f);
            lens.lineTo(18.2f, 5.2f);
            lens.lineTo(18.2f, 12.0f);
            lens.lineTo(13.8f, 10.0f);
            c.drawPath(lens, stroke);
            Path arc = new Path();
            arc.moveTo(3.4f, 18.6f);
            arc.quadTo(12.0f, 14.0f, 20.6f, 18.6f);
            c.drawPath(arc, stroke);
            c.drawCircle(12.0f, 16.3f, 1.4f, fill);
        } else if ("anim_onion".equals(k)) {
            // Ghosted back frame + crisp front frame
            c.drawCircle(8.8f, 12.0f, 5.6f, subtle);
            c.drawCircle(15.0f, 12.0f, 5.6f, stroke);
        } else if ("anim_cycle_ease".equals(k)) {
            // Smooth cubic Bezier S-curve with tangent handles
            Path p = new Path();
            p.moveTo(4.2f, 18.6f);
            p.cubicTo(11.5f, 18.6f, 12.5f, 5.4f, 19.8f, 5.4f);
            c.drawPath(p, stroke);
            c.drawCircle(4.2f, 18.6f, 1.5f, fill);
            c.drawCircle(19.8f, 5.4f, 1.5f, fill);
            c.drawLine(4.2f, 18.6f, 10.2f, 18.6f, subtle);
            c.drawLine(13.8f, 5.4f, 19.8f, 5.4f, subtle);
        } else if ("anim_preset_turntable".equals(k)) {
            // 3D 360° orbital ring with front-pass occlusion gap (SF rotate.3d feel)
            c.drawLine(12.0f, 4.0f, 12.0f, 13.8f, subtle);
            c.drawLine(12.0f, 18.2f, 12.0f, 20.2f, subtle);
            c.drawArc(rf(3.2f, 8.2f, 20.8f, 16.4f), 20f, 305f, false, stroke);
            c.drawLine(19.6f, 13.6f, 16.4f, 12.6f, stroke);
            c.drawLine(19.6f, 13.6f, 18.4f, 16.6f, stroke);
        } else if ("anim_preset_bounce".equals(k)) {
            // Parabolic double bounce + ball cleanly riding apex + ground
            c.drawLine(3.2f, 19.2f, 20.8f, 19.2f, subtle);
            Path p = new Path();
            p.moveTo(3.8f, 18.4f);
            p.quadTo(8.6f, 1.4f, 13.4f, 18.4f);
            p.quadTo(16.8f, 10.4f, 20.2f, 18.4f);
            c.drawPath(p, stroke);
            c.drawCircle(8.6f, 9.8f, 2.1f, fill);
        } else if ("anim_preset_float".equals(k)) {
            // Smooth sine wave + floating diamond above
            Path wave = new Path();
            wave.moveTo(3.2f, 16.6f);
            wave.cubicTo(7.4f, 12.4f, 10.6f, 20.6f, 14.8f, 16.6f);
            wave.quadTo(18.0f, 13.6f, 20.8f, 16.2f);
            c.drawPath(wave, subtle);
            drawDiamondStroke(c, 12.0f, 8.2f, 4.2f);
        } else if (k.startsWith("export_")) {
            // SF square.and.arrow.up
            Path tray = new Path();
            tray.moveTo(4.4f, 12.6f);
            tray.lineTo(4.4f, 17.6f);
            tray.quadTo(4.4f, 19.8f, 6.6f, 19.8f);
            tray.lineTo(17.4f, 19.8f);
            tray.quadTo(19.6f, 19.8f, 19.6f, 17.6f);
            tray.lineTo(19.6f, 12.6f);
            c.drawPath(tray, stroke);
            c.drawLine(12.0f, 14.8f, 12.0f, 4.2f, stroke);
            c.drawLine(12.0f, 4.2f, 8.2f, 8.0f, stroke);
            c.drawLine(12.0f, 4.2f, 15.8f, 8.0f, stroke);
        } else if ("render_quad".equals(k)) {
            // SF square.grid.2x2
            c.drawRoundRect(rf(3.8f, 3.8f, 10.6f, 10.6f), 1.8f, 1.8f, stroke);
            c.drawRoundRect(rf(13.4f, 3.8f, 20.2f, 10.6f), 1.8f, 1.8f, stroke);
            c.drawRoundRect(rf(3.8f, 13.4f, 10.6f, 20.2f), 1.8f, 1.8f, stroke);
            c.drawRoundRect(rf(13.4f, 13.4f, 20.2f, 20.2f), 1.8f, 1.8f, stroke);
        } else if ("mode_render".equals(k) || k.startsWith("render_")) {
            // SF camera
            Path body = new Path();
            body.moveTo(3.4f, 9.4f);
            body.quadTo(3.4f, 7.2f, 5.6f, 7.2f);
            body.lineTo(8.2f, 7.2f);
            body.lineTo(9.6f, 5.0f);
            body.lineTo(14.4f, 5.0f);
            body.lineTo(15.8f, 7.2f);
            body.lineTo(18.4f, 7.2f);
            body.quadTo(20.6f, 7.2f, 20.6f, 9.4f);
            body.lineTo(20.6f, 17.2f);
            body.quadTo(20.6f, 19.4f, 18.4f, 19.4f);
            body.lineTo(5.6f, 19.4f);
            body.quadTo(3.4f, 19.4f, 3.4f, 17.2f);
            body.close();
            c.drawPath(body, stroke);
            c.drawCircle(12.0f, 13.2f, 3.3f, stroke);
        } else if ("select".equals(k)) {
            // Crisp macOS cursor arrow
            Path p = new Path();
            p.moveTo(6.2f, 4.0f);
            p.lineTo(6.2f, 18.4f);
            p.lineTo(10.2f, 14.6f);
            p.lineTo(13.4f, 20.0f);
            p.lineTo(15.6f, 18.8f);
            p.lineTo(12.6f, 13.6f);
            p.lineTo(17.8f, 13.2f);
            p.close();
            c.drawPath(p, stroke);
        } else if ("gizmo".equals(k)) {
            // Unified 3D Transform Gizmo: rotation arc + 3D XYZ arrows + center hub
            c.drawArc(rf(4.8f, 4.8f, 19.2f, 19.2f), 25f, 220f, false, stroke);
            c.drawLine(12.0f, 12.0f, 12.0f, 3.4f, stroke);
            c.drawLine(12.0f, 3.4f, 9.7f, 6.0f, stroke);
            c.drawLine(12.0f, 3.4f, 14.3f, 6.0f, stroke);
            c.drawLine(12.0f, 12.0f, 20.2f, 15.8f, stroke);
            c.drawLine(20.2f, 15.8f, 17.0f, 16.5f, stroke);
            c.drawLine(20.2f, 15.8f, 18.7f, 13.0f, stroke);
            c.drawLine(12.0f, 12.0f, 4.4f, 16.6f, stroke);
            c.drawCircle(12.0f, 12.0f, 1.8f, fill);
        } else if ("move".equals(k)) {
            // Balanced 4-way gizmo arrows
            c.drawLine(12.0f, 3.6f, 12.0f, 20.4f, stroke);
            c.drawLine(3.6f, 12.0f, 20.4f, 12.0f, stroke);
            c.drawLine(12.0f, 3.6f, 9.4f, 6.2f, stroke);
            c.drawLine(12.0f, 3.6f, 14.6f, 6.2f, stroke);
            c.drawLine(12.0f, 20.4f, 9.4f, 17.8f, stroke);
            c.drawLine(12.0f, 20.4f, 14.6f, 17.8f, stroke);
            c.drawLine(3.6f, 12.0f, 6.2f, 9.4f, stroke);
            c.drawLine(3.6f, 12.0f, 6.2f, 14.6f, stroke);
            c.drawLine(20.4f, 12.0f, 17.8f, 9.4f, stroke);
            c.drawLine(20.4f, 12.0f, 17.8f, 14.6f, stroke);
        } else if ("rotate".equals(k) || "deform_twist".equals(k) || "deform_bend".equals(k)) {
            // SF arrow.clockwise: 290deg clockwise sweep ending cleanly at upper-right (-45deg)
            c.drawArc(rf(4.4f, 4.4f, 19.6f, 19.6f), 25f, 290f, false, stroke);
            // Tip at -45deg: (12 + 7.6*0.707, 12 - 7.6*0.707) = (17.37, 6.63)
            c.drawLine(17.4f, 6.6f, 17.6f, 2.8f, stroke);
            c.drawLine(17.4f, 6.6f, 13.6f, 6.4f, stroke);
        } else if ("scale".equals(k) || "deform_taper".equals(k)) {
            // SF arrow.up.left.and.arrow.down.right
            c.drawRoundRect(rf(4.2f, 12.2f, 11.8f, 19.8f), 1.8f, 1.8f, stroke);
            c.drawLine(12.2f, 11.8f, 19.6f, 4.4f, stroke);
            c.drawLine(14.8f, 4.4f, 19.6f, 4.4f, stroke);
            c.drawLine(19.6f, 4.4f, 19.6f, 9.2f, stroke);
        } else if ("duplicate".equals(k)) {
            // SF square.on.square
            c.drawRoundRect(rf(8.2f, 4.0f, 19.8f, 15.6f), 2.4f, 2.4f, stroke);
            Path back = new Path();
            back.moveTo(15.6f, 18.4f);
            back.quadTo(15.6f, 20.0f, 13.8f, 20.0f);
            back.lineTo(6.0f, 20.0f);
            back.quadTo(4.2f, 20.0f, 4.2f, 18.2f);
            back.lineTo(4.2f, 10.2f);
            back.quadTo(4.2f, 8.4f, 5.8f, 8.4f);
            c.drawPath(back, stroke);
        } else if ("join_all".equals(k)) {
            // Overlapping union squares
            c.drawRoundRect(rf(4.0f, 4.0f, 14.4f, 14.4f), 2.2f, 2.2f, stroke);
            c.drawRoundRect(rf(9.6f, 9.6f, 20.0f, 20.0f), 2.2f, 2.2f, stroke);
        } else if ("delete_obj".equals(k) || "delete_face".equals(k) || "voxel_remove".equals(k)) {
            // SF trash
            c.drawLine(4.6f, 6.8f, 19.4f, 6.8f, stroke);
            c.drawRoundRect(rf(9.0f, 3.8f, 15.0f, 6.8f), 1.2f, 1.2f, stroke);
            Path bin = new Path();
            bin.moveTo(6.4f, 6.8f);
            bin.lineTo(7.4f, 18.0f);
            bin.quadTo(7.6f, 19.8f, 9.4f, 19.8f);
            bin.lineTo(14.6f, 19.8f);
            bin.quadTo(16.4f, 19.8f, 16.6f, 18.0f);
            bin.lineTo(17.6f, 6.8f);
            c.drawPath(bin, stroke);
            c.drawLine(10.2f, 10.4f, 10.5f, 16.4f, subtle);
            c.drawLine(13.8f, 10.4f, 13.5f, 16.4f, subtle);
        } else if ("toggle_shade".equals(k)) {
            // Half-shaded sphere (SF circle.lefthalf.filled)
            c.drawCircle(12.0f, 12.0f, 8.0f, stroke);
            Path half = new Path();
            half.addArc(rf(4.4f, 4.4f, 19.6f, 19.6f), 90f, 180f);
            half.close();
            c.drawPath(half, fill);
        } else if ("wireframe".equals(k)) {
            // Isometric wireframe cube with inner diagonal
            drawIsoCube(c, true);
        } else if ("add_cube".equals(k) || "mode_poly".equals(k) || "subdivide".equals(k)) {
            // Crisp isometric 3D cube (SF cube)
            drawIsoCube(c, false);
        } else if ("sub_vert".equals(k)) {
            c.drawRoundRect(rf(5.2f, 5.2f, 18.8f, 18.8f), 1.4f, 1.4f, subtle);
            c.drawCircle(5.2f, 5.2f, 2.0f, fill);
            c.drawCircle(18.8f, 5.2f, 2.0f, fill);
            c.drawCircle(5.2f, 18.8f, 2.0f, fill);
            c.drawCircle(18.8f, 18.8f, 2.0f, fill);
        } else if ("sub_edge".equals(k)) {
            c.drawLine(5.8f, 18.2f, 18.2f, 5.8f, stroke);
            c.drawCircle(5.8f, 18.2f, 2.1f, fill);
            c.drawCircle(18.2f, 5.8f, 2.1f, fill);
        } else if ("sub_face".equals(k) || "select_all".equals(k)) {
            c.drawRoundRect(rf(4.4f, 4.4f, 19.6f, 19.6f), 2.4f, 2.4f, stroke);
            if ("select_all".equals(k)) {
                c.drawRoundRect(rf(8.6f, 8.6f, 15.4f, 15.4f), 1.4f, 1.4f, subtle);
            }
        } else if ("loop_cut".equals(k)) {
            c.drawRoundRect(rf(4.4f, 4.4f, 19.6f, 19.6f), 2.2f, 2.2f, stroke);
            c.drawLine(12.0f, 4.6f, 12.0f, 19.4f, stroke);
        } else if ("triangulate".equals(k) || "poke".equals(k)) {
            c.drawRoundRect(rf(4.4f, 4.4f, 19.6f, 19.6f), 2.2f, 2.2f, stroke);
            c.drawLine(5.0f, 5.0f, 19.0f, 19.0f, stroke);
            if ("poke".equals(k)) c.drawLine(19.0f, 5.0f, 5.0f, 19.0f, subtle);
        } else if ("extrude".equals(k) || "inset".equals(k) || "bevel".equals(k) || "flip_normals".equals(k)) {
            c.drawRoundRect(rf(5.4f, 12.6f, 18.6f, 19.8f), 2.0f, 2.0f, stroke);
            c.drawLine(12.0f, 12.2f, 12.0f, 4.0f, stroke);
            c.drawLine(12.0f, 4.0f, 8.6f, 7.4f, stroke);
            c.drawLine(12.0f, 4.0f, 15.4f, 7.4f, stroke);
        } else if ("mirror_x".equals(k) || "toggle_sym_x".equals(k)) {
            c.drawLine(12.0f, 3.8f, 12.0f, 20.2f, subtle);
            c.drawRoundRect(rf(3.6f, 6.6f, 9.2f, 17.4f), 1.8f, 1.8f, stroke);
            c.drawRoundRect(rf(14.8f, 6.6f, 20.4f, 17.4f), 1.8f, 1.8f, stroke);
        } else if ("brush_size_down".equals(k)) {
            // Brush radius minus: circle + minus
            c.drawCircle(12.0f, 12.0f, 7.2f, stroke);
            c.drawLine(8.6f, 12.0f, 15.4f, 12.0f, stroke);
        } else if ("brush_size_up".equals(k)) {
            // Brush radius plus: circle + plus
            c.drawCircle(12.0f, 12.0f, 8.2f, stroke);
            c.drawLine(8.4f, 12.0f, 15.6f, 12.0f, stroke);
            c.drawLine(12.0f, 8.4f, 12.0f, 15.6f, stroke);
        } else if ("mode_sculpt".equals(k) || "smooth".equals(k) || k.startsWith("brush_")) {
            c.drawCircle(12.0f, 12.0f, 8.0f, stroke);
            c.drawOval(rf(4.0f, 8.8f, 20.0f, 15.2f), subtle);
        } else if ("mode_voxel".equals(k) || "voxel_add".equals(k) || "stud_brick".equals(k)) {
            c.drawRoundRect(rf(3.6f, 10.6f, 20.4f, 19.4f), 2.0f, 2.0f, stroke);
            c.drawRoundRect(rf(5.8f, 6.4f, 10.4f, 10.6f), 1.2f, 1.2f, stroke);
            c.drawRoundRect(rf(13.6f, 6.4f, 18.2f, 10.6f), 1.2f, 1.2f, stroke);
        } else if ("edit_paint_brush".equals(k)) {
            // Artist Paintbrush: angled handle + ferrule + tapered bristle tip
            Path handle = new Path();
            handle.moveTo(19.6f, 4.4f);
            handle.lineTo(11.6f, 12.4f);
            handle.lineTo(13.6f, 14.4f);
            handle.lineTo(20.6f, 6.2f);
            handle.close();
            c.drawPath(handle, stroke);
            c.drawLine(10.6f, 11.4f, 14.6f, 15.4f, stroke);
            Path tip = new Path();
            tip.moveTo(11.4f, 12.6f);
            tip.quadTo(7.2f, 13.0f, 6.4f, 16.6f);
            tip.quadTo(5.8f, 19.2f, 3.8f, 19.8f);
            tip.quadTo(8.2f, 20.4f, 11.0f, 17.8f);
            tip.quadTo(12.6f, 16.2f, 13.4f, 14.6f);
            tip.close();
            c.drawPath(tip, stroke);
        } else if ("edit_paint_bucket".equals(k)) {
            // Paint Bucket: tilted bucket + handle + pouring paint drop
            Path bkt = new Path();
            bkt.moveTo(5.2f, 11.6f);
            bkt.lineTo(11.8f, 5.0f);
            bkt.lineTo(18.0f, 11.2f);
            bkt.lineTo(11.4f, 17.8f);
            bkt.close();
            c.drawPath(bkt, stroke);
            c.drawLine(8.2f, 4.6f, 11.8f, 8.2f, stroke);
            Path drop = new Path();
            drop.moveTo(19.2f, 14.2f);
            drop.quadTo(21.2f, 17.2f, 19.2f, 19.2f);
            drop.quadTo(17.2f, 17.2f, 19.2f, 14.2f);
            drop.close();
            c.drawPath(drop, fill);
        } else if ("edit_paint_smudge".equals(k)) {
            // Smudge / Blend: soft swirling blend stroke + fingertip dot
            Path sw1 = new Path();
            sw1.moveTo(4.2f, 16.4f);
            sw1.cubicTo(7.4f, 10.0f, 11.2f, 18.8f, 15.8f, 11.2f);
            c.drawPath(sw1, stroke);
            Path sw2 = new Path();
            sw2.moveTo(6.2f, 19.4f);
            sw2.cubicTo(10.0f, 15.2f, 13.6f, 20.6f, 18.8f, 14.8f);
            c.drawPath(sw2, subtle);
            c.drawCircle(17.4f, 7.4f, 2.6f, stroke);
        } else if ("edit_paint_erase".equals(k)) {
            // Tilted Studio Eraser + clean baseline
            Path er = new Path();
            er.moveTo(4.6f, 14.4f);
            er.lineTo(13.0f, 6.0f);
            er.quadTo(14.4f, 4.6f, 15.8f, 6.0f);
            er.lineTo(19.4f, 9.6f);
            er.quadTo(20.8f, 11.0f, 19.4f, 12.4f);
            er.lineTo(12.2f, 19.6f);
            er.lineTo(7.6f, 19.6f);
            er.lineTo(4.6f, 16.6f);
            er.quadTo(3.6f, 15.6f, 4.6f, 14.4f);
            er.close();
            c.drawPath(er, stroke);
            c.drawLine(9.4f, 9.8f, 15.6f, 16.0f, subtle);
            c.drawLine(12.2f, 19.6f, 20.2f, 19.6f, stroke);
        } else if ("edit_paint_eyedrop".equals(k)) {
            // Eyedropper Pipette
            c.drawLine(14.2f, 6.2f, 17.8f, 9.8f, stroke);
            Path bulb = new Path();
            bulb.moveTo(15.2f, 7.2f);
            bulb.lineTo(17.6f, 4.8f);
            bulb.quadTo(19.2f, 3.6f, 20.2f, 4.8f);
            bulb.quadTo(21.2f, 6.0f, 19.8f, 7.4f);
            bulb.lineTo(17.2f, 9.4f);
            c.drawPath(bulb, stroke);
            Path tube = new Path();
            tube.moveTo(14.8f, 8.2f);
            tube.lineTo(7.2f, 15.8f);
            tube.lineTo(4.8f, 19.2f);
            tube.lineTo(8.2f, 16.8f);
            tube.lineTo(15.8f, 9.2f);
            c.drawPath(tube, stroke);
        } else if ("edit_paint_grad".equals(k)) {
            // Linear Gradient Frame
            c.drawRoundRect(rf(4.0f, 4.0f, 20.0f, 20.0f), 2.6f, 2.6f, stroke);
            c.drawRect(rf(4.8f, 4.8f, 9.4f, 19.2f), fill);
            c.drawLine(12.6f, 5.2f, 12.6f, 18.8f, stroke);
            c.drawLine(16.0f, 5.2f, 16.0f, 18.8f, subtle);
        } else if ("paint_fill".equals(k)) {
            // Fill All Mesh: rounded cube/frame filled lower half + sparkle
            c.drawRoundRect(rf(4.0f, 4.0f, 20.0f, 20.0f), 2.8f, 2.8f, stroke);
            c.drawRoundRect(rf(5.2f, 12.0f, 18.8f, 18.8f), 1.4f, 1.4f, fill);
            c.drawCircle(12.0f, 8.2f, 1.4f, stroke);
        } else if ("paint_color_wheel".equals(k)) {
            // Circular Color Wheel Picker: outer hue ring + 6 radial spokes + center selector dot
            c.drawCircle(12.0f, 12.0f, 8.4f, stroke);
            c.drawCircle(12.0f, 12.0f, 3.6f, stroke);
            for (int i = 0; i < 6; i++) {
                double a = i * Math.PI / 3.0;
                c.drawLine(
                    12.0f + (float) Math.cos(a) * 3.8f, 12.0f + (float) Math.sin(a) * 3.8f,
                    12.0f + (float) Math.cos(a) * 8.2f, 12.0f + (float) Math.sin(a) * 8.2f,
                    subtle);
            }
            c.drawCircle(12.0f, 12.0f, 1.5f, fill);
        } else if ("mode_paint".equals(k) || k.startsWith("paint_")) {
            c.drawCircle(12.0f, 12.0f, 8.0f, stroke);
            c.drawCircle(9.0f, 9.6f, 1.4f, fill);
            c.drawCircle(14.8f, 9.2f, 1.4f, fill);
            c.drawCircle(9.2f, 14.6f, 1.4f, fill);
        } else if ("bone_add".equals(k)) {
            // Octahedral Bone + crisp '+' badge
            c.drawCircle(6.2f, 17.8f, 2.0f, stroke);
            Path b = new Path();
            b.moveTo(7.8f, 16.2f);
            b.lineTo(9.2f, 11.4f);
            b.lineTo(14.2f, 9.8f);
            b.lineTo(12.4f, 14.8f);
            b.close();
            c.drawPath(b, stroke);
            c.drawLine(17.6f, 4.2f, 17.6f, 9.8f, stroke);
            c.drawLine(14.8f, 7.0f, 20.4f, 7.0f, stroke);
        } else if ("mode_rig".equals(k) || "bone_select".equals(k) || k.startsWith("rig_")) {
            // SF Octahedral Armature Bone (diagonal joint-to-joint)
            c.drawCircle(6.8f, 17.2f, 2.2f, stroke);
            c.drawCircle(17.2f, 6.8f, 1.8f, stroke);
            Path bone = new Path();
            bone.moveTo(8.4f, 15.6f);
            bone.lineTo(10.0f, 10.6f);
            bone.lineTo(15.8f, 8.2f);
            bone.lineTo(13.4f, 14.0f);
            bone.close();
            c.drawPath(bone, stroke);
        } else if ("bone_place".equals(k)) {
            // Bone + Plus badge
            c.drawCircle(6.4f, 17.6f, 2.0f, stroke);
            c.drawLine(8.0f, 16.0f, 13.6f, 10.4f, stroke);
            c.drawCircle(14.8f, 9.2f, 1.5f, subtle);
            c.drawLine(17.4f, 4.2f, 17.4f, 9.8f, stroke);
            c.drawLine(14.6f, 7.0f, 20.2f, 7.0f, stroke);
        } else if ("bone_extrude".equals(k)) {
            // Bone + upward extension arrow
            c.drawCircle(9.0f, 18.2f, 2.0f, stroke);
            c.drawLine(9.0f, 16.0f, 9.0f, 10.6f, stroke);
            c.drawCircle(9.0f, 8.8f, 1.6f, subtle);
            c.drawLine(16.0f, 15.5f, 16.0f, 4.8f, stroke);
            c.drawLine(13.2f, 7.6f, 16.0f, 4.8f, stroke);
            c.drawLine(18.8f, 7.6f, 16.0f, 4.8f, stroke);
        } else if ("bone_subdiv".equals(k)) {
            // Split bone with center joint dot
            c.drawCircle(12.0f, 4.8f, 1.8f, stroke);
            c.drawLine(12.0f, 6.8f, 12.0f, 9.8f, stroke);
            c.drawCircle(12.0f, 12.0f, 1.9f, fill);
            c.drawLine(12.0f, 14.2f, 12.0f, 17.2f, stroke);
            c.drawCircle(12.0f, 19.2f, 1.8f, stroke);
        } else if ("bone_mirror".equals(k)) {
            // Symmetric twin bones across center axis
            c.drawLine(12.0f, 3.8f, 12.0f, 20.2f, subtle);
            c.drawCircle(6.4f, 7.2f, 1.8f, stroke);
            c.drawLine(6.4f, 9.2f, 6.4f, 14.8f, stroke);
            c.drawCircle(6.4f, 16.8f, 1.8f, stroke);
            c.drawCircle(17.6f, 7.2f, 1.8f, stroke);
            c.drawLine(17.6f, 9.2f, 17.6f, 14.8f, stroke);
            c.drawCircle(17.6f, 16.8f, 1.8f, stroke);
        } else if ("bone_bind".equals(k)) {
            // Bone linked to mesh frame
            c.drawRoundRect(rf(3.8f, 3.8f, 20.2f, 20.2f), 3.0f, 3.0f, subtle);
            c.drawCircle(8.4f, 15.6f, 1.8f, stroke);
            c.drawLine(9.8f, 14.2f, 14.2f, 9.8f, stroke);
            c.drawCircle(15.6f, 8.4f, 1.8f, stroke);
        } else if ("bone_humanoid".equals(k)) {
            // Minimalist Apple rig figure
            c.drawCircle(12.0f, 5.2f, 2.1f, stroke);
            c.drawLine(12.0f, 7.5f, 12.0f, 14.2f, stroke);
            c.drawLine(6.0f, 10.0f, 18.0f, 10.0f, stroke);
            c.drawLine(12.0f, 14.2f, 8.2f, 20.0f, stroke);
            c.drawLine(12.0f, 14.2f, 15.8f, 20.0f, stroke);
        } else if ("bone_reset_pose".equals(k)) {
            // Circular reset arrow around joint dot
            c.drawArc(rf(4.6f, 4.6f, 19.4f, 19.4f), -50f, 280f, false, stroke);
            c.drawLine(16.6f, 5.2f, 19.6f, 6.6f, stroke);
            c.drawLine(18.2f, 9.6f, 19.6f, 6.6f, stroke);
            c.drawCircle(12.0f, 12.0f, 1.9f, fill);
        } else if ("bone_delete".equals(k)) {
            // Bone + crisp X
            c.drawCircle(6.8f, 17.2f, 1.9f, stroke);
            c.drawLine(8.2f, 15.8f, 13.0f, 11.0f, stroke);
            c.drawLine(14.6f, 5.4f, 19.4f, 10.2f, stroke);
            c.drawLine(19.4f, 5.4f, 14.6f, 10.2f, stroke);
        } else if (k.startsWith("cad_")) {
            c.drawCircle(12.0f, 12.0f, 8.0f, stroke);
            c.drawCircle(12.0f, 12.0f, 3.8f, stroke);
        } else if ("light_sun".equals(k) || "light_env_cycle".equals(k) || "light_sun_rot".equals(k)) {
            // SF sun.max: crisp 4.0u core + 8 symmetric rays
            c.drawCircle(12.0f, 12.0f, 4.0f, stroke);
            for (int i = 0; i < 8; i++) {
                double a = i * Math.PI / 4.0;
                float r1 = 6.8f, r2 = 9.4f;
                c.drawLine(
                    12.0f + (float) Math.cos(a) * r1, 12.0f + (float) Math.sin(a) * r1,
                    12.0f + (float) Math.cos(a) * r2, 12.0f + (float) Math.sin(a) * r2,
                    stroke);
            }
        } else if ("light_point".equals(k)) {
            // SF lightbulb
            c.drawArc(rf(6.4f, 3.6f, 17.6f, 14.8f), 145f, 250f, false, stroke);
            c.drawLine(8.8f, 13.4f, 9.4f, 16.6f, stroke);
            c.drawLine(15.2f, 13.4f, 14.6f, 16.6f, stroke);
            c.drawLine(9.2f, 17.0f, 14.8f, 17.0f, stroke);
            c.drawLine(10.0f, 19.6f, 14.0f, 19.6f, stroke);
        } else if ("light_spot".equals(k)) {
            // SF studio spotlight cone + beam rays
            Path lamp = new Path();
            lamp.moveTo(9.2f, 4.4f);
            lamp.lineTo(14.8f, 4.4f);
            lamp.lineTo(17.6f, 11.4f);
            lamp.lineTo(6.4f, 11.4f);
            lamp.close();
            c.drawPath(lamp, stroke);
            c.drawLine(8.2f, 14.6f, 5.6f, 19.6f, subtle);
            c.drawLine(12.0f, 14.6f, 12.0f, 20.0f, stroke);
            c.drawLine(15.8f, 14.6f, 18.4f, 19.6f, subtle);
        } else if ("light_area".equals(k)) {
            // SF studio softbox area panel
            c.drawRoundRect(rf(4.2f, 4.8f, 19.8f, 13.4f), 2.2f, 2.2f, stroke);
            c.drawLine(8.0f, 16.4f, 6.8f, 19.6f, subtle);
            c.drawLine(12.0f, 16.4f, 12.0f, 20.0f, stroke);
            c.drawLine(16.0f, 16.4f, 17.2f, 19.6f, subtle);
        } else if ("env_hdri".equals(k)) {
            // SF globe environment sphere
            c.drawCircle(12.0f, 12.0f, 8.2f, stroke);
            c.drawOval(rf(8.2f, 3.8f, 15.8f, 20.2f), subtle);
            c.drawLine(4.0f, 12.0f, 20.0f, 12.0f, subtle);
        } else if ("exposure".equals(k)) {
            // SF plusminus.circle
            c.drawCircle(12.0f, 12.0f, 8.4f, stroke);
            c.drawLine(8.8f, 9.2f, 15.2f, 9.2f, stroke);
            c.drawLine(12.0f, 6.4f, 12.0f, 12.0f, stroke);
            c.drawLine(8.8f, 15.4f, 15.2f, 15.4f, stroke);
        } else if ("render_bg".equals(k) || "render_bg_toggle".equals(k)) {
            // SF checkerboard transparency frame
            c.drawRoundRect(rf(3.8f, 3.8f, 20.2f, 20.2f), 2.8f, 2.8f, stroke);
            c.drawRect(rf(6.4f, 6.4f, 11.6f, 11.6f), fill);
            c.drawRect(rf(12.4f, 12.4f, 17.6f, 17.6f), fill);
        } else if ("render_res_cycle".equals(k)) {
            // SF aspectratio frame + inner corner brackets
            c.drawRoundRect(rf(3.2f, 5.2f, 20.8f, 18.8f), 2.6f, 2.6f, stroke);
            c.drawLine(6.8f, 9.0f, 9.8f, 9.0f, subtle);
            c.drawLine(6.8f, 9.0f, 6.8f, 12.0f, subtle);
            c.drawLine(17.2f, 15.0f, 14.2f, 15.0f, subtle);
            c.drawLine(17.2f, 15.0f, 17.2f, 12.0f, subtle);
        } else if ("render_clay_toggle".equals(k)) {
            // SF circle.lefthalf.filled clay sphere
            c.drawCircle(12.0f, 12.0f, 8.2f, stroke);
            c.drawArc(rf(5.4f, 5.4f, 18.6f, 18.6f), 90f, 180f, true, fill);
        } else if ("multiselect".equals(k)) {
            // SF checklist: two stacked checkboxes + lines
            c.drawRoundRect(rf(3.8f, 4.8f, 9.2f, 10.2f), 1.4f, 1.4f, stroke);
            c.drawLine(12.0f, 7.5f, 20.2f, 7.5f, stroke);
            c.drawRoundRect(rf(3.8f, 13.8f, 9.2f, 19.2f), 1.4f, 1.4f, stroke);
            c.drawLine(12.0f, 16.5f, 20.2f, 16.5f, stroke);
            c.drawCircle(6.5f, 7.5f, 1.1f, fill);
            c.drawCircle(6.5f, 16.5f, 1.1f, fill);
        } else if ("check_on".equals(k)) {
            // SF checkmark.square
            c.drawRoundRect(rf(3.8f, 3.8f, 20.2f, 20.2f), 3.0f, 3.0f, stroke);
            Path chk = new Path();
            chk.moveTo(7.6f, 12.2f);
            chk.lineTo(10.8f, 15.4f);
            chk.lineTo(16.8f, 8.8f);
            c.drawPath(chk, stroke);
        } else if ("check_off".equals(k)) {
            // SF square outline
            c.drawRoundRect(rf(3.8f, 3.8f, 20.2f, 20.2f), 3.0f, 3.0f, subtle);
        } else {
            drawDiamondStroke(c, 12.0f, 12.0f, 7.6f);
        }
    }

    private void drawIsoCube(Canvas c, boolean wireframe) {
        Path hex = new Path();
        hex.moveTo(12.0f, 3.4f);
        hex.lineTo(19.6f, 7.6f);
        hex.lineTo(19.6f, 16.4f);
        hex.lineTo(12.0f, 20.6f);
        hex.lineTo(4.4f, 16.4f);
        hex.lineTo(4.4f, 7.6f);
        hex.close();
        c.drawPath(hex, stroke);
        c.drawLine(4.6f, 7.8f, 12.0f, 12.0f, stroke);
        c.drawLine(19.4f, 7.8f, 12.0f, 12.0f, stroke);
        c.drawLine(12.0f, 12.0f, 12.0f, 20.4f, stroke);
        if (wireframe) {
            c.drawLine(12.0f, 3.6f, 12.0f, 12.0f, subtle);
            c.drawLine(4.6f, 16.2f, 12.0f, 12.0f, subtle);
            c.drawLine(19.4f, 16.2f, 12.0f, 12.0f, subtle);
        }
    }

    private void drawDiamondStroke(Canvas c, float cx, float cy, float r) {
        Path p = new Path();
        p.moveTo(cx, cy - r);
        p.lineTo(cx + r, cy);
        p.lineTo(cx, cy + r);
        p.lineTo(cx - r, cy);
        p.close();
        c.drawPath(p, stroke);
    }

    private void drawDiamondFill(Canvas c, float cx, float cy, float r) {
        Path p = new Path();
        p.moveTo(cx, cy - r);
        p.lineTo(cx + r, cy);
        p.lineTo(cx, cy + r);
        p.lineTo(cx - r, cy);
        p.close();
        c.drawPath(p, fill);
    }

    private void drawSparkle(Canvas c, float cx, float cy, float r, boolean outline) {
        float m = r * 0.28f;
        Path p = new Path();
        p.moveTo(cx, cy - r);
        p.quadTo(cx, cy - m, cx + r, cy);
        p.quadTo(cx, cy + m, cx, cy + r);
        p.quadTo(cx, cy + m, cx - r, cy);
        p.quadTo(cx, cy - m, cx, cy - r);
        p.close();
        c.drawPath(p, outline ? stroke : fill);
    }

    @Override public void setAlpha(int alpha) {
        stroke.setAlpha(alpha);
        fill.setAlpha(alpha);
        subtle.setAlpha(alpha / 2);
    }
    @Override public void setColorFilter(ColorFilter cf) {
        stroke.setColorFilter(cf);
        fill.setColorFilter(cf);
        subtle.setColorFilter(cf);
    }
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
}
