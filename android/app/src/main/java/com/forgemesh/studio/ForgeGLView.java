package com.forgemesh.studio;

import android.content.Context;
import android.opengl.GLES30;
import android.opengl.GLSurfaceView;
import android.view.MotionEvent;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/**
 * ForgeMesh Studio v1.0.0 — OpenGL ES 3.0 PBR Studio 3D Viewport:
 * - Real 12-float PBR GPU VBOs (pos, norm, color, metallic, roughness, highlight) with GGX/Blinn-Phong specular & Fresnel.
 * - 4 Viewport Shading Modes: Solid Studio PBR (0), MatCap Sculpt Clay (1), Wireframe (2), X-Ray (3).
 * - Radial distance-faded Studio Floor Grid (major + minor subdivisions + Red X / Blue Z axes).
 * - Crisp Blender-Orange Selection Outline Overlay + Circular Edit-Mode Vertex Dots + 3D Axis-Constrained XYZ Gizmos.
 * - 1-finger touch routes to Rust raycast face/edge/vert picking, gizmo axis drag, sculpting, painting, or orbiting;
 *   2-finger pinch zooms & pans.
 */
public class ForgeGLView extends GLSurfaceView {
    private final RendererImpl renderer;
    private float prevX, prevY, downX, downY, maxMoveDist = 0f, prevPinchDist = -1f, prevMidX, prevMidY;
    private boolean wasMultiTouch = false;
    private boolean toolCapturedTouch = false;
    private Runnable onSceneChanged;

    public ForgeGLView(Context context) {
        super(context);
        setEGLContextClientVersion(3);
        setPreserveEGLContextOnPause(true);
        renderer = new RendererImpl();
        setRenderer(renderer);
        setRenderMode(RENDERMODE_CONTINUOUSLY);
    }

    public void setOnSceneChangedListener(Runnable listener) {
        this.onSceneChanged = listener;
    }

    public void reloadMesh() {
        queueEvent(renderer::markDirty);
    }

    public void toggleWireframe() {
        queueEvent(renderer::toggleWireframe);
    }

    public void setShadingMode(int mode) {
        queueEvent(() -> renderer.setShadingMode(mode));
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
                prevX = e.getX();
                prevY = e.getY();
                downX = prevX; downY = prevY; maxMoveDist = 0f; wasMultiTouch = false;
                prevPinchDist = -1f;
                float ndcX = (prevX / w) * 2f - 1f;
                float ndcY = 1f - (prevY / h) * 2f;
                int consumed = NativeBridge.viewportTouch(0, ndcX, ndcY, 0f, 0f, aspect);
                toolCapturedTouch = (consumed != 0);
                reloadMesh();
                notifySceneChanged();
                return true;
            }
            case MotionEvent.ACTION_POINTER_DOWN: {
                if (count >= 2) {
                    toolCapturedTouch = false;
                    wasMultiTouch = true;
                    prevPinchDist = pinchDist(e);
                    prevMidX = (e.getX(0) + e.getX(1)) * 0.5f;
                    prevMidY = (e.getY(0) + e.getY(1)) * 0.5f;
                }
                return true;
            }
            case MotionEvent.ACTION_MOVE: {
                if (count >= 2) {
                    float d = pinchDist(e);
                    float mx = (e.getX(0) + e.getX(1)) * 0.5f;
                    float my = (e.getY(0) + e.getY(1)) * 0.5f;
                    if (prevPinchDist > 0f) {
                        NativeBridge.orbitCamera(0f, 0f, (prevPinchDist - d) * 0.015f);
                        NativeBridge.panCamera(mx - prevMidX, my - prevMidY);
                    }
                    prevPinchDist = d;
                    prevMidX = mx;
                    prevMidY = my;
                } else {
                    float cx = e.getX(), cy = e.getY();
                    float dx = cx - prevX, dy = cy - prevY;
                    float dd = (float) Math.hypot(cx - downX, cy - downY);
                    if (dd > maxMoveDist) maxMoveDist = dd;
                    prevX = cx; prevY = cy;
                    if (toolCapturedTouch) {
                        float ndcX = (cx / w) * 2f - 1f;
                        float ndcY = 1f - (cy / h) * 2f;
                        NativeBridge.viewportTouch(1, ndcX, ndcY, dx, dy, aspect);
                        reloadMesh();
                    } else {
                        NativeBridge.orbitCamera(-dx * 0.38f, dy * 0.38f, 0f);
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
                    reloadMesh();
                    notifySceneChanged();
                } else if (e.getActionMasked() == MotionEvent.ACTION_UP && !wasMultiTouch) {
                    float tapSlop = 14f * getResources().getDisplayMetrics().density;
                    if (maxMoveDist < tapSlop) {
                        int tapChanged = NativeBridge.viewportTouch(3, ndcX, ndcY, 0f, 0f, aspect);
                        if (tapChanged != 0) {
                            reloadMesh();
                            notifySceneChanged();
                        }
                    }
                }
                toolCapturedTouch = false;
                prevPinchDist = -1f;
                return true;
            }
            case MotionEvent.ACTION_POINTER_UP:
                prevPinchDist = -1f;
                return true;
        }
        return super.onTouchEvent(e);
    }

    private float pinchDist(MotionEvent e) {
        float dx = e.getX(0) - e.getX(1);
        float dy = e.getY(0) - e.getY(1);
        return (float) Math.sqrt(dx * dx + dy * dy);
    }

    private static final class RendererImpl implements Renderer {
        private int meshProgram, lineProgram, gridProgram, pointProgram;
        private int meshVbo, wireVbo, selOverlayVbo, editPointsVbo, gridVbo, gizmoVbo;
        private int meshVerts = 0, wireVerts = 0, selVerts = 0, editPointVerts = 0, gridVerts = 0, gizmoVerts = 0;
        private float aspect = 1.0f;
        private boolean dirty = true;
        private boolean showWireframe = false;
        private int shadingMode = 0; // 0=Solid PBR, 1=MatCap Clay, 2=Wireframe, 3=X-Ray
        private long lastNs = 0L;

        void markDirty() { dirty = true; }
        void toggleWireframe() { showWireframe = !showWireframe; }
        void setShadingMode(int m) { shadingMode = m; }

        private static final String MESH_VS =
            "#version 300 es\n" +
            "uniform mat4 uVP;\n" +
            "layout(location=0) in vec3 aPos;\n" +
            "layout(location=1) in vec3 aNorm;\n" +
            "layout(location=2) in vec3 aCol;\n" +
            "layout(location=3) in vec3 aPbr;\n" + // x=metallic, y=roughness, z=highlight
            "out vec3 vWorldPos; out vec3 vNorm; out vec3 vCol; out vec3 vPbr;\n" +
            "void main(){\n" +
            "  vWorldPos = aPos; vNorm = aNorm; vCol = aCol; vPbr = aPbr;\n" +
            "  gl_Position = uVP * vec4(aPos, 1.0);\n" +
            "}";

        private static final String MESH_FS =
            "#version 300 es\n" +
            "precision highp float;\n" +
            "uniform vec3 uEyePos;\n" +
            "uniform int uShadingMode;\n" +
            "in vec3 vWorldPos; in vec3 vNorm; in vec3 vCol; in vec3 vPbr;\n" +
            "out vec4 fragColor;\n" +
            "void main(){\n" +
            "  vec3 N = normalize(vNorm + vec3(0.0, 1e-5, 0.0));\n" +
            "  if (!gl_FrontFacing) N = -N;\n" +
            "  vec3 V = normalize(uEyePos - vWorldPos);\n" +
            "  float met = clamp(vPbr.x, 0.0, 1.0);\n" +
            "  float rough = clamp(vPbr.y, 0.05, 1.0);\n" +
            "  float hflag = vPbr.z;\n" +
            "  vec3 base = (uShadingMode == 1) ? vec3(0.76, 0.50, 0.42) : vCol;\n" +
            "  vec3 L1 = normalize(vec3(0.58, 0.86, 0.52));\n" +
            "  vec3 L2 = normalize(vec3(-0.72, 0.35, -0.45));\n" +
            "  float diff1 = max(dot(N, L1), 0.0);\n" +
            "  float diff2 = max(dot(N, L2), 0.0) * 0.34;\n" +
            "  vec3 H = normalize(L1 + V);\n" +
            "  float shininess = mix(96.0, 6.0, rough * rough);\n" +
            "  float specPow = pow(max(dot(N, H), 0.0), shininess);\n" +
            "  vec3 specTint = mix(vec3(0.08), base, met);\n" +
            "  vec3 spec = specTint * specPow * mix(1.4, 0.2, rough);\n" +
            "  float fresnel = pow(1.0 - max(dot(N, V), 0.0), 3.0);\n" +
            "  float hemi = 0.24 + 0.16 * (N.y * 0.5 + 0.5);\n" +
            "  vec3 diffCol = base * (1.0 - met * 0.55) * (hemi + diff1 * 0.80 + diff2);\n" +
            "  vec3 col = diffCol + spec + vec3(0.24, 0.28, 0.34) * fresnel * (0.28 + 0.35 * met);\n" +
            "  if (hflag > 1.5) {\n" +
            "    col = mix(col, vec3(1.0, 0.56, 0.14), 0.45);\n" +
            "  } else if (hflag > 0.5) {\n" +
            "    col += vec3(1.0, 0.58, 0.18) * fresnel * 0.24;\n" +
            "  }\n" +
            "  float alpha = (uShadingMode == 3) ? 0.42 : 1.0;\n" +
            "  fragColor = vec4(clamp(col, 0.0, 1.0), alpha);\n" +
            "}";

        private static final String LINE_VS =
            "#version 300 es\n" +
            "uniform mat4 uVP;\n" +
            "layout(location=0) in vec3 aPos;\n" +
            "layout(location=1) in vec3 aCol;\n" +
            "out vec3 vCol;\n" +
            "void main(){ vCol = aCol; gl_Position = uVP * vec4(aPos, 1.0); }";

        private static final String LINE_FS =
            "#version 300 es\n" +
            "precision mediump float;\n" +
            "in vec3 vCol; out vec4 fragColor;\n" +
            "void main(){ fragColor = vec4(vCol, 1.0); }";

        private static final String GRID_VS =
            "#version 300 es\n" +
            "uniform mat4 uVP;\n" +
            "layout(location=0) in vec3 aPos;\n" +
            "layout(location=1) in vec3 aCol;\n" +
            "out vec3 vCol; out vec3 vPos;\n" +
            "void main(){ vCol = aCol; vPos = aPos; gl_Position = uVP * vec4(aPos, 1.0); }";

        private static final String GRID_FS =
            "#version 300 es\n" +
            "precision mediump float;\n" +
            "in vec3 vCol; in vec3 vPos; out vec4 fragColor;\n" +
            "void main(){\n" +
            "  float dist = length(vPos.xz);\n" +
            "  float fade = clamp(1.0 - smoothstep(4.0, 12.0, dist), 0.0, 1.0);\n" +
            "  fragColor = vec4(vCol, fade * 0.85);\n" +
            "}";

        private static final String POINT_VS =
            "#version 300 es\n" +
            "uniform mat4 uVP;\n" +
            "layout(location=0) in vec3 aPos;\n" +
            "layout(location=1) in vec3 aCol;\n" +
            "out vec3 vCol;\n" +
            "void main(){ vCol = aCol; gl_Position = uVP * vec4(aPos, 1.0); gl_PointSize = 14.0; }";

        private static final String POINT_FS =
            "#version 300 es\n" +
            "precision mediump float;\n" +
            "in vec3 vCol; out vec4 fragColor;\n" +
            "void main(){\n" +
            "  float d = length(gl_PointCoord - vec2(0.5));\n" +
            "  if (d > 0.48) discard;\n" +
            "  fragColor = vec4(vCol, 1.0);\n" +
            "}";

        @Override
        public void onSurfaceCreated(GL10 gl, EGLConfig config) {
            GLES30.glClearColor(0.118f, 0.118f, 0.118f, 1.0f);
            GLES30.glEnable(GLES30.GL_DEPTH_TEST);
            GLES30.glEnable(GLES30.GL_BLEND);
            GLES30.glBlendFunc(GLES30.GL_SRC_ALPHA, GLES30.GL_ONE_MINUS_SRC_ALPHA);
            GLES30.glEnable(GLES30.GL_POLYGON_OFFSET_FILL);
            GLES30.glPolygonOffset(1.0f, 1.0f);

            meshProgram = linkProgram(MESH_VS, MESH_FS);
            lineProgram = linkProgram(LINE_VS, LINE_FS);
            gridProgram = linkProgram(GRID_VS, GRID_FS);
            pointProgram = linkProgram(POINT_VS, POINT_FS);

            int[] vbos = new int[6];
            GLES30.glGenBuffers(6, vbos, 0);
            meshVbo = vbos[0];
            wireVbo = vbos[1];
            selOverlayVbo = vbos[2];
            editPointsVbo = vbos[3];
            gridVbo = vbos[4];
            gizmoVbo = vbos[5];

            uploadGridVbo();
            dirty = true;
            lastNs = System.nanoTime();
        }

        @Override
        public void onSurfaceChanged(GL10 gl, int w, int h) {
            GLES30.glViewport(0, 0, w, h);
            aspect = (h > 0) ? ((float) w / (float) h) : 1.0f;
        }

        @Override
        public void onDrawFrame(GL10 gl) {
            long now = System.nanoTime();
            float dt = Math.min((now - lastNs) / 1e9f, 0.05f);
            lastNs = now;
            if (NativeBridge.tick(dt) != 0) dirty = true;

            if (dirty) {
                meshVerts = uploadFloatVbo(meshVbo, NativeBridge.getVertexBuffer(), 12);
                wireVerts = uploadFloatVbo(wireVbo, NativeBridge.getWireframeBuffer(), 6);
                selVerts = uploadFloatVbo(selOverlayVbo, NativeBridge.getSelectionOverlayBuffer(), 6);
                editPointVerts = uploadFloatVbo(editPointsVbo, NativeBridge.getEditPointsBuffer(), 6);
                gizmoVerts = uploadFloatVbo(gizmoVbo, NativeBridge.getGizmoBuffer(), 6);
                dirty = false;
            }

            GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT | GLES30.GL_DEPTH_BUFFER_BIT);
            float[] vp = NativeBridge.getCameraVP(aspect);
            float[] eye = NativeBridge.getCameraEye();

            // 1. Distance-Faded Studio Floor Grid
            drawLineProgramVbo(gridProgram, gridVbo, gridVerts, vp, 1.5f);

            // 2. Shaded 3D PBR Meshes (skipped in pure Wireframe mode=2)
            if (meshVerts > 0 && shadingMode != 2) {
                if (shadingMode == 3) GLES30.glDepthMask(false);
                GLES30.glUseProgram(meshProgram);
                GLES30.glUniformMatrix4fv(GLES30.glGetUniformLocation(meshProgram, "uVP"), 1, false, vp, 0);
                GLES30.glUniform3f(GLES30.glGetUniformLocation(meshProgram, "uEyePos"), eye[0], eye[1], eye[2]);
                GLES30.glUniform1i(GLES30.glGetUniformLocation(meshProgram, "uShadingMode"), shadingMode);
                GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, meshVbo);
                int stride = 12 * 4;
                GLES30.glEnableVertexAttribArray(0);
                GLES30.glVertexAttribPointer(0, 3, GLES30.GL_FLOAT, false, stride, 0);
                GLES30.glEnableVertexAttribArray(1);
                GLES30.glVertexAttribPointer(1, 3, GLES30.GL_FLOAT, false, stride, 3 * 4);
                GLES30.glEnableVertexAttribArray(2);
                GLES30.glVertexAttribPointer(2, 3, GLES30.GL_FLOAT, false, stride, 6 * 4);
                GLES30.glEnableVertexAttribArray(3);
                GLES30.glVertexAttribPointer(3, 3, GLES30.GL_FLOAT, false, stride, 9 * 4);
                GLES30.glDrawArrays(GLES30.GL_TRIANGLES, 0, meshVerts);
                GLES30.glDisableVertexAttribArray(0);
                GLES30.glDisableVertexAttribArray(1);
                GLES30.glDisableVertexAttribArray(2);
                GLES30.glDisableVertexAttribArray(3);
                GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, 0);
                if (shadingMode == 3) GLES30.glDepthMask(true);
            }

            // 3. Full Wireframe Overlay (when toggled or Wireframe/X-Ray shading mode)
            if ((showWireframe || shadingMode == 2 || shadingMode == 3) && wireVerts > 0) {
                drawLineProgramVbo(lineProgram, wireVbo, wireVerts, vp, 1.5f);
            }

            // 4. Blender Orange Selection Outline / Edit-Mode Selected Faces & Cage
            if (selVerts > 0) {
                drawLineProgramVbo(lineProgram, selOverlayVbo, selVerts, vp, 2.2f);
            }

            // 5. Edit-Mode Vertex Points
            if (editPointVerts > 0) {
                GLES30.glDisable(GLES30.GL_DEPTH_TEST);
                GLES30.glUseProgram(pointProgram);
                GLES30.glUniformMatrix4fv(GLES30.glGetUniformLocation(pointProgram, "uVP"), 1, false, vp, 0);
                GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, editPointsVbo);
                int stride = 6 * 4;
                GLES30.glEnableVertexAttribArray(0);
                GLES30.glVertexAttribPointer(0, 3, GLES30.GL_FLOAT, false, stride, 0);
                GLES30.glEnableVertexAttribArray(1);
                GLES30.glVertexAttribPointer(1, 3, GLES30.GL_FLOAT, false, stride, 3 * 4);
                GLES30.glDrawArrays(GLES30.GL_POINTS, 0, editPointVerts);
                GLES30.glDisableVertexAttribArray(0);
                GLES30.glDisableVertexAttribArray(1);
                GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, 0);
                GLES30.glEnable(GLES30.GL_DEPTH_TEST);
            }

            // 6. 3D XYZ Transform Gizmo (always crisp on top)
            if (gizmoVerts > 0) {
                GLES30.glDisable(GLES30.GL_DEPTH_TEST);
                drawLineProgramVbo(lineProgram, gizmoVbo, gizmoVerts, vp, 4.5f);
                GLES30.glEnable(GLES30.GL_DEPTH_TEST);
            }
        }

        private void drawLineProgramVbo(int prog, int vbo, int count, float[] vp, float lineWidth) {
            if (count <= 0) return;
            GLES30.glUseProgram(prog);
            GLES30.glLineWidth(lineWidth);
            GLES30.glUniformMatrix4fv(GLES30.glGetUniformLocation(prog, "uVP"), 1, false, vp, 0);
            GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, vbo);
            int stride = 6 * 4;
            GLES30.glEnableVertexAttribArray(0);
            GLES30.glVertexAttribPointer(0, 3, GLES30.GL_FLOAT, false, stride, 0);
            GLES30.glEnableVertexAttribArray(1);
            GLES30.glVertexAttribPointer(1, 3, GLES30.GL_FLOAT, false, stride, 3 * 4);
            GLES30.glDrawArrays(GLES30.GL_LINES, 0, count);
            GLES30.glDisableVertexAttribArray(0);
            GLES30.glDisableVertexAttribArray(1);
            GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, 0);
        }

        private int uploadFloatVbo(int vbo, float[] data, int floatsPerVert) {
            if (data == null || data.length == 0) return 0;
            FloatBuffer fb = ByteBuffer.allocateDirect(data.length * 4)
                .order(ByteOrder.nativeOrder()).asFloatBuffer();
            fb.put(data).position(0);
            GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, vbo);
            GLES30.glBufferData(GLES30.GL_ARRAY_BUFFER, data.length * 4, fb, GLES30.GL_DYNAMIC_DRAW);
            GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, 0);
            return data.length / floatsPerVert;
        }

        private void uploadGridVbo() {
            int half = 12;
            int totalLines = (half * 2 + 1) * 2;
            float[] arr = new float[totalLines * 2 * 6];
            int idx = 0;
            for (int i = -half; i <= half; i++) {
                boolean isMajor = (i % 4 == 0);
                float base = isMajor ? 0.30f : 0.21f;
                float rx = (i == 0) ? 0.82f : base, gx = (i == 0) ? 0.26f : base, bx = (i == 0) ? 0.30f : base + 0.03f;
                idx = putLine(arr, idx, -half, 0f, i, half, 0f, i, rx, gx, bx);
                float rz = (i == 0) ? 0.28f : base, gz = (i == 0) ? 0.56f : base, bz = (i == 0) ? 0.92f : base + 0.03f;
                idx = putLine(arr, idx, i, 0f, -half, i, 0f, half, rz, gz, bz);
            }
            gridVerts = uploadFloatVbo(gridVbo, arr, 6);
        }

        private int putLine(float[] a, int i, float x0, float y0, float z0, float x1, float y1, float z1, float r, float g, float b) {
            a[i++]=x0; a[i++]=y0; a[i++]=z0; a[i++]=r; a[i++]=g; a[i++]=b;
            a[i++]=x1; a[i++]=y1; a[i++]=z1; a[i++]=r; a[i++]=g; a[i++]=b;
            return i;
        }

        private int linkProgram(String vs, String fs) {
            int v = compile(GLES30.GL_VERTEX_SHADER, vs);
            int f = compile(GLES30.GL_FRAGMENT_SHADER, fs);
            int p = GLES30.glCreateProgram();
            GLES30.glAttachShader(p, v);
            GLES30.glAttachShader(p, f);
            GLES30.glLinkProgram(p);
            return p;
        }

        private int compile(int type, String src) {
            int s = GLES30.glCreateShader(type);
            GLES30.glShaderSource(s, src);
            GLES30.glCompileShader(s);
            return s;
        }
    }
}
