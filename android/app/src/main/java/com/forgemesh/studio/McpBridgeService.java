package com.forgemesh.studio;

import android.os.Handler;
import android.os.Looper;
import android.util.Base64;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Pure-Java Local + Remote MCP Bridge for ForgeMesh Studio (zero external dependencies).
 *
 * Full human-parity 3D Studio MCP toolset (22 AI-efficient tools + batch_execute + visual screenshot):
 * - Inspection & Eyes: get_scene_info, screenshot (single / 4-view quad PNG), get_rig_info,
 *   get_timeline_info, get_session_info
 * - Native 3D Creation: add_primitive (inline name/transform/material/smooth), create_loft, create_mesh
 * - Object & Poly Editing: edit_object, mesh_edit (extrude/inset/bevel/loop_cut/deform/modifiers/retopo/CAD booleans)
 * - Human Viewport Tools: set_mode, viewport_stroke (sculpt/knife/paint/voxel strokes), set_camera (orbit/pan/presets)
 * - Studio Pipelines: uv_edit, rig_control, animate_control, lighting_control, history
 * - File I/O & Turbo Batch: import_3d_model, export_3d_model, run_action, batch_execute
 */
public final class McpBridgeService {

    public interface HostCallback {
        void onSceneMutated(String toastMsg);
        void onTunnelStateChanged(String statusLabel, boolean remoteConnected, boolean localRunning);
        boolean getAutoFitImports();
        void onAiStepStatus(String stepLabel);
    }

    public static final String DEFAULT_WORKER_BASE = "https://forgemesh-studio.od8684688.workers.dev";
    public static final int LOCAL_MCP_PORT = 8765;
    public static final String APP_VERSION = "6.1.0";
    private static final String[] PROTOCOL_VERSIONS = { "2025-06-18", "2025-03-26", "2024-11-05" };
    private static final long CLIENT_IDLE_MS = 10L * 60L * 1000L;
    private static final long REGISTER_REFRESH_MS = 15L * 60L * 1000L;

    private static final String AI_INSTRUCTIONS =
        "Connected live to ForgeMesh Studio v4.5 on Android — a Blender-level pure-Rust 3D modeling, Surface Nets SDF/metaball, "
        + "procedural CAD, modifier stack, bmesh topology, sculpting, 512px procedural UV painting, hierarchy, rigging, animation, and PBR studio.\n"
        + "1. ULTRA-LOW-TOKEN PROCEDURAL & ORGANIC CREATION (native pure-Rust, zero OBJ overhead):\n"
        + "   - `create_sdf_sculpt`: build smooth organic characters, creatures, rocks, and metaballs from analytical SDF primitives "
        + "(sphere/ellipsoid/capsule/round_box/torus) with smooth_union/smooth_subtract/smooth_intersect Surface Nets extraction.\n"
        + "   - `create_lathe` / `create_sweep` / `create_extrude_2d` / `create_loft` / `create_mesh` / `add_primitive`: all support "
        + "inline position/rotation/scale, parent_id, PBR color/metallic/roughness, procedural shaders, emissive, and smooth_shaded.\n"
        + "2. BLENDER MODIFIERS, SMOOTH BOOLEANS, HIERARCHY & UV PAINTING: Use `boolean_op` (Surface Nets SDF with `smooth_k` fillet), "
        + "`modifier_stack`, `edit_elements`, `set_parent` (cycle-safe parent-child rigs/assemblies), `sculpt_dab`, `voxel_ops`, and "
        + "`paint_uv` (up to 512x512 canvas with resize/circle/line/rect/gradient/noise/checker/fill).\n"
        + "3. SPATIAL GROUNDING, AUTO-FRAMING & EYES: Call `inspect_bounds` for exact world AABB (min/max/center/size) to prevent floating/clipping, "
        + "`frame_scene` (or `auto_frame: true` on `screenshot`/`batch_execute`) to frame the subject perfectly, and chain up to 40 steps in `batch_execute`.";

    private static final class ClientSession {
        final String name;
        long lastSeenMs;
        ClientSession(String name, long lastSeenMs) {
            this.name = name;
            this.lastSeenMs = lastSeenMs;
        }
    }

    private final HostCallback host;
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private final List<String> recentLogs = new ArrayList<>();
    private final Map<String, ClientSession> activeClients = new LinkedHashMap<>();

    private volatile boolean remoteEnabled = false;
    private volatile boolean localEnabled = false;
    private volatile boolean remoteConnected = false;
    private volatile String workerBaseUrl = DEFAULT_WORKER_BASE;
    private volatile String token = "";
    private volatile boolean liveWatchEnabled = true;
    private volatile int liveWatchStepMs = 220;

    private Thread remoteThread;
    private Thread localThread;
    private ServerSocket localServerSocket;

    public McpBridgeService(HostCallback host) {
        this.host = host;
    }

    public static String generateToken() {
        byte[] bytes = new byte[12];
        new SecureRandom().nextBytes(bytes);
        StringBuilder sb = new StringBuilder("fm_");
        for (byte b : bytes) {
            sb.append(String.format(Locale.US, "%02x", b & 0xFF));
        }
        return sb.toString();
    }

    private static String generateSessionId() {
        byte[] bytes = new byte[10];
        new SecureRandom().nextBytes(bytes);
        StringBuilder sb = new StringBuilder("fms_");
        for (byte b : bytes) {
            sb.append(String.format(Locale.US, "%02x", b & 0xFF));
        }
        return sb.toString();
    }

    public static String normalizeBaseUrl(String raw) {
        if (raw == null) return DEFAULT_WORKER_BASE;
        String s = raw.trim();
        while (s.endsWith("/")) s = s.substring(0, s.length() - 1);
        if (s.isEmpty()) return DEFAULT_WORKER_BASE;
        if (!s.startsWith("http://") && !s.startsWith("https://")) {
            s = "https://" + s;
        }
        return s;
    }

    private static String negotiateProtocol(String requested) {
        if (requested != null) {
            for (String v : PROTOCOL_VERSIONS) {
                if (v.equals(requested)) return v;
            }
        }
        return PROTOCOL_VERSIONS[0];
    }

    public String getToken() { return token; }

    public String getPublicMcpUrl() {
        return normalizeBaseUrl(workerBaseUrl) + "/" + token;
    }

    public String getApiMcpUrl() {
        return normalizeBaseUrl(workerBaseUrl) + "/api/mcp/" + token;
    }

    public String getOpenApiUrl() {
        return normalizeBaseUrl(workerBaseUrl) + "/api/gpt/openapi.json";
    }

    public String getLocalMcpUrl() {
        return "http://127.0.0.1:" + LOCAL_MCP_PORT + "/" + token;
    }

    public boolean isRemoteConnected() { return remoteConnected; }
    public boolean isRemoteEnabled() { return remoteEnabled; }
    public boolean isLocalEnabled() { return localEnabled; }
    public boolean isLiveWatchEnabled() { return liveWatchEnabled; }
    public int getLiveWatchStepMs() { return liveWatchStepMs; }
    public void setLiveWatch(boolean enabled, int stepMs) {
        this.liveWatchEnabled = enabled;
        this.liveWatchStepMs = Math.max(60, Math.min(600, stepMs));
    }

    public synchronized int getActiveClientCount() {
        pruneClientsLocked();
        return activeClients.size();
    }

    public synchronized List<String> getRecentLogs() {
        return new ArrayList<>(recentLogs);
    }

    private synchronized void pruneClientsLocked() {
        long cutoff = System.currentTimeMillis() - CLIENT_IDLE_MS;
        Iterator<Map.Entry<String, ClientSession>> it = activeClients.entrySet().iterator();
        while (it.hasNext()) {
            if (it.next().getValue().lastSeenMs < cutoff) it.remove();
        }
    }

    private synchronized void touchClient(String key, String clientName) {
        pruneClientsLocked();
        String safeName = (clientName == null || clientName.trim().isEmpty()) ? "mcp-client" : clientName.trim();
        activeClients.put(key, new ClientSession(safeName, System.currentTimeMillis()));
    }

    private synchronized void removeClient(String key) {
        if (key != null) activeClients.remove(key);
    }

    private synchronized void pushLog(String entry) {
        String ts = new SimpleDateFormat("HH:mm:ss", Locale.US).format(new Date());
        recentLogs.add(0, "[" + ts + "] " + entry);
        while (recentLogs.size() > 12) recentLogs.remove(recentLogs.size() - 1);
    }

    public void configure(String baseUrl, String authToken, boolean enableRemote, boolean enableLocal) {
        String prevToken = this.token;
        String prevBase = this.workerBaseUrl;
        String nextBase = normalizeBaseUrl(baseUrl);
        String nextToken = (authToken == null || authToken.trim().length() < 12) ? generateToken() : authToken.trim();

        boolean tokenChanged = !prevToken.isEmpty() && !prevToken.equals(nextToken);
        if (tokenChanged && remoteEnabled) {
            sendDisconnectAsync(prevBase, prevToken);
        }

        this.workerBaseUrl = nextBase;
        this.token = nextToken;

        if (tokenChanged && remoteEnabled) {
            setRemoteEnabled(false);
        }
        setRemoteEnabled(enableRemote);
        setLocalEnabled(enableLocal);
        notifyState();
    }

    public synchronized void setRemoteEnabled(boolean enable) {
        if (this.remoteEnabled == enable && (!enable || (remoteThread != null && remoteThread.isAlive()))) {
            return;
        }
        this.remoteEnabled = enable;
        if (!enable) {
            boolean wasConnected = remoteConnected;
            remoteConnected = false;
            if (remoteThread != null) {
                remoteThread.interrupt();
                remoteThread = null;
            }
            if (wasConnected && !token.isEmpty()) {
                sendDisconnectAsync(workerBaseUrl, token);
            }
            pushLog("Remote tunnel stopped");
            notifyState();
            return;
        }
        pushLog("Connecting to " + workerBaseUrl);
        remoteThread = new Thread(this::runRemoteTunnelLoop, "ForgeMesh-MCP-Remote");
        remoteThread.setDaemon(true);
        remoteThread.start();
        notifyState();
    }

    public synchronized void setLocalEnabled(boolean enable) {
        if (this.localEnabled == enable && (!enable || (localThread != null && localThread.isAlive()))) {
            return;
        }
        this.localEnabled = enable;
        if (!enable) {
            closeLocalSocket();
            if (localThread != null) {
                localThread.interrupt();
                localThread = null;
            }
            pushLog("Local MCP server stopped");
            notifyState();
            return;
        }
        localThread = new Thread(this::runLocalServerLoop, "ForgeMesh-MCP-Local");
        localThread.setDaemon(true);
        localThread.start();
        notifyState();
    }

    public synchronized void shutdown() {
        setRemoteEnabled(false);
        setLocalEnabled(false);
    }

    private void closeLocalSocket() {
        try {
            if (localServerSocket != null) {
                localServerSocket.close();
                localServerSocket = null;
            }
        } catch (Exception ignored) {}
    }

    private void notifyState() {
        final int clients = getActiveClientCount();
        final String suffix = clients > 0 ? (" • " + clients + (clients == 1 ? " client" : " clients")) : "";
        final String lbl;
        if (remoteEnabled && remoteConnected) lbl = "ONLINE • REMOTE TUNNEL" + suffix;
        else if (remoteEnabled) lbl = "CONNECTING TUNNEL...";
        else if (localEnabled) lbl = "LOCAL ONLY (127.0.0.1:" + LOCAL_MCP_PORT + ")" + suffix;
        else lbl = "OFFLINE";
        final boolean rc = remoteConnected;
        final boolean lr = localEnabled;
        mainHandler.post(() -> host.onTunnelStateChanged(lbl, rc, lr));
    }

    // ==================== REMOTE CLOUDFLARE WORKER TUNNEL ====================

    private void runRemoteTunnelLoop() {
        int backoffMs = 1000;
        long lastRegisterMs = 0L;
        while (remoteEnabled && !Thread.currentThread().isInterrupted()) {
            HttpURLConnection conn = null;
            try {
                long now = System.currentTimeMillis();
                if (now - lastRegisterMs > REGISTER_REFRESH_MS) {
                    if (postRemoteRegister()) {
                        lastRegisterMs = now;
                    }
                }

                String pollUrl = normalizeBaseUrl(workerBaseUrl) + "/bridge/" + token + "/poll";
                conn = (HttpURLConnection) new URL(pollUrl).openConnection();
                conn.setRequestMethod("GET");
                conn.setConnectTimeout(10000);
                conn.setReadTimeout(30000);
                conn.setRequestProperty("Accept", "application/json");
                conn.setRequestProperty("User-Agent", "ForgeMeshStudio/" + APP_VERSION);

                int code = conn.getResponseCode();
                if (code == 200) {
                    if (!remoteConnected) {
                        remoteConnected = true;
                        pushLog("Remote tunnel connected");
                        notifyState();
                    }
                    backoffMs = 1000;
                    String body = readAll(conn.getInputStream());
                    JSONObject msg = new JSONObject(body);
                    if (msg.optBoolean("has_job", false)) {
                        String reqId = msg.optString("request_id", "");
                        String clientName = msg.optString("client", "remote-client");
                        JSONObject payload = msg.optJSONObject("payload");
                        if (payload != null) {
                            touchClient("remote:" + clientName, clientName);
                            JSONObject rpcResp = handleJsonRpc(payload, clientName);
                            if (rpcResp != null) {
                                postRemoteReply(reqId, rpcResp);
                            }
                            notifyState();
                        }
                    }
                } else {
                    if (remoteConnected) {
                        remoteConnected = false;
                        notifyState();
                    }
                    pushLog("Tunnel HTTP " + code);
                    Thread.sleep(backoffMs);
                    backoffMs = Math.min(12000, backoffMs * 2);
                }
            } catch (InterruptedException ie) {
                break;
            } catch (Exception e) {
                if (remoteConnected) {
                    remoteConnected = false;
                    notifyState();
                }
                pushLog("Tunnel retry: " + (e.getMessage() != null ? e.getMessage() : e.getClass().getSimpleName()));
                try {
                    Thread.sleep(backoffMs);
                } catch (InterruptedException ie) {
                    break;
                }
                backoffMs = Math.min(12000, backoffMs * 2);
            } finally {
                if (conn != null) conn.disconnect();
            }
        }
        remoteConnected = false;
        notifyState();
    }

    private boolean postRemoteRegister() {
        HttpURLConnection conn = null;
        try {
            String regUrl = normalizeBaseUrl(workerBaseUrl) + "/bridge/" + token + "/register";
            conn = (HttpURLConnection) new URL(regUrl).openConnection();
            conn.setRequestMethod("POST");
            conn.setDoOutput(true);
            conn.setConnectTimeout(8000);
            conn.setReadTimeout(8000);
            conn.setRequestProperty("Content-Type", "application/json; charset=utf-8");
            conn.setRequestProperty("User-Agent", "ForgeMeshStudio/" + APP_VERSION);

            JSONObject body = new JSONObject();
            body.put("version", APP_VERSION);
            body.put("tools", buildToolsList());
            byte[] outBytes = body.toString().getBytes(StandardCharsets.UTF_8);
            try (OutputStream os = conn.getOutputStream()) {
                os.write(outBytes);
            }
            return conn.getResponseCode() == 200;
        } catch (Exception ignored) {
            return false;
        } finally {
            if (conn != null) conn.disconnect();
        }
    }

    private void sendDisconnectAsync(String base, String tok) {
        Thread t = new Thread(() -> {
            HttpURLConnection conn = null;
            try {
                String url = normalizeBaseUrl(base) + "/bridge/" + tok + "/disconnect";
                conn = (HttpURLConnection) new URL(url).openConnection();
                conn.setRequestMethod("DELETE");
                conn.setConnectTimeout(4000);
                conn.setReadTimeout(4000);
                conn.setRequestProperty("User-Agent", "ForgeMeshStudio/" + APP_VERSION);
                conn.getResponseCode();
            } catch (Exception ignored) {
            } finally {
                if (conn != null) conn.disconnect();
            }
        }, "ForgeMesh-MCP-Disconnect");
        t.setDaemon(true);
        t.start();
    }

    private void postRemoteReply(String requestId, JSONObject rpcResponse) {
        HttpURLConnection conn = null;
        try {
            String replyUrl = normalizeBaseUrl(workerBaseUrl) + "/bridge/" + token + "/reply";
            conn = (HttpURLConnection) new URL(replyUrl).openConnection();
            conn.setRequestMethod("POST");
            conn.setDoOutput(true);
            conn.setConnectTimeout(10000);
            conn.setReadTimeout(15000);
            conn.setRequestProperty("Content-Type", "application/json; charset=utf-8");

            JSONObject wrapper = new JSONObject();
            wrapper.put("request_id", requestId);
            wrapper.put("response", rpcResponse);
            byte[] outBytes = wrapper.toString().getBytes(StandardCharsets.UTF_8);
            try (OutputStream os = conn.getOutputStream()) {
                os.write(outBytes);
            }
            conn.getResponseCode();
        } catch (Exception e) {
            pushLog("Reply error: " + e.getMessage());
        } finally {
            if (conn != null) conn.disconnect();
        }
    }

    // ==================== LOCAL LOOPBACK MCP SERVER ====================

    private void runLocalServerLoop() {
        try {
            localServerSocket = new ServerSocket(LOCAL_MCP_PORT, 8, InetAddress.getByName("127.0.0.1"));
            pushLog("Local MCP listening on 127.0.0.1:" + LOCAL_MCP_PORT);
            notifyState();
            while (localEnabled && !Thread.currentThread().isInterrupted()) {
                Socket client = localServerSocket.accept();
                new Thread(() -> handleLocalHttpClient(client), "ForgeMesh-MCP-Conn").start();
            }
        } catch (Exception e) {
            if (localEnabled) {
                pushLog("Local server error: " + e.getMessage());
            }
        } finally {
            closeLocalSocket();
        }
    }

    private void handleLocalHttpClient(Socket sock) {
        try (Socket s = sock) {
            s.setSoTimeout(20000);
            InputStream in = s.getInputStream();
            OutputStream out = s.getOutputStream();

            BufferedReader br = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8));
            String requestLine = br.readLine();
            if (requestLine == null) return;
            String[] parts = requestLine.split(" ");
            String method = parts.length > 0 ? parts[0] : "GET";
            String rawPath = parts.length > 1 ? parts[1] : "/";
            int qIdx = rawPath.indexOf('?');
            String path = qIdx >= 0 ? rawPath.substring(0, qIdx) : rawPath;

            int contentLen = 0;
            String authHeader = "";
            String sessionId = "";
            String protoHeader = "";
            String acceptHeader = "";
            String line;
            while ((line = br.readLine()) != null && !line.isEmpty()) {
                String lower = line.toLowerCase(Locale.US);
                if (lower.startsWith("content-length:")) {
                    contentLen = Integer.parseInt(line.substring(15).trim());
                } else if (lower.startsWith("authorization:")) {
                    authHeader = line.substring(14).trim();
                } else if (lower.startsWith("mcp-session-id:")) {
                    sessionId = line.substring(15).trim();
                } else if (lower.startsWith("mcp-protocol-version:")) {
                    protoHeader = line.substring(21).trim();
                } else if (lower.startsWith("accept:")) {
                    acceptHeader = line.substring(7).trim().toLowerCase(Locale.US);
                }
            }

            if ("OPTIONS".equals(method)) {
                writeHttp(out, 204, "", null, PROTOCOL_VERSIONS[0]);
                return;
            }

            if (path.startsWith("/.well-known/oauth-")) {
                writeHttp(out, 404, "{\"error\":\"not_found\",\"message\":\"OAuth not configured\"}", null, PROTOCOL_VERSIONS[0]);
                return;
            }

            boolean pathMatchesToken = path.equals("/" + token)
                || path.equals("/mcp/" + token)
                || path.equals("/api/mcp/" + token);
            boolean bearerOk = authHeader.equals("Bearer " + token) || authHeader.equals("bearer " + token);
            boolean validRoute = pathMatchesToken || path.equals("/") || path.equals("/mcp");
            if (!validRoute) {
                writeHttp(out, 404, "{\"error\":\"not_found\"}", null, PROTOCOL_VERSIONS[0]);
                return;
            }
            if (!pathMatchesToken && !bearerOk) {
                writeHttp(out, 401, rpcError(null, -32000, "Unauthorized: invalid token").toString(), null, PROTOCOL_VERSIONS[0]);
                return;
            }

            if ("DELETE".equals(method)) {
                removeClient(sessionId);
                writeHttp(out, 204, "", null, negotiateProtocol(protoHeader));
                notifyState();
                return;
            }

            if ("GET".equals(method)) {
                if (acceptHeader.contains("text/event-stream")) {
                    writeHttp(out, 405, "", null, negotiateProtocol(protoHeader));
                    return;
                }
                JSONObject st = new JSONObject();
                st.put("ok", true);
                st.put("server", "forgemesh-studio-mcp");
                st.put("version", APP_VERSION);
                st.put("protocol", PROTOCOL_VERSIONS[0]);
                st.put("transport", "local-streamable-http");
                writeHttp(out, 200, st.toString(), null, PROTOCOL_VERSIONS[0]);
                return;
            }

            char[] buf = new char[Math.max(0, Math.min(contentLen, 8 * 1024 * 1024))];
            int read = 0;
            while (read < buf.length) {
                int r = br.read(buf, read, buf.length - read);
                if (r < 0) break;
                read += r;
            }
            JSONObject req = new JSONObject(new String(buf, 0, read));
            String rpcMethod = req.optString("method", "");
            String negotiated = negotiateProtocol(protoHeader);
            String outSession = sessionId.isEmpty() ? null : sessionId;

            if ("initialize".equals(rpcMethod)) {
                JSONObject params = req.optJSONObject("params");
                String asked = params != null ? params.optString("protocolVersion", "") : "";
                negotiated = negotiateProtocol(asked);
                String cName = "local-client";
                if (params != null && params.optJSONObject("clientInfo") != null) {
                    cName = params.optJSONObject("clientInfo").optString("name", "local-client");
                }
                outSession = generateSessionId();
                touchClient(outSession, cName);
                notifyState();
            } else if (!sessionId.isEmpty()) {
                touchClient(sessionId, "local-client");
            }

            JSONObject resp = handleJsonRpc(req, "local-client");
            if (resp == null) {
                writeHttp(out, 202, "", outSession, negotiated);
            } else {
                writeHttp(out, 200, resp.toString(), outSession, negotiated);
            }
        } catch (Exception ignored) {}
    }

    private static void writeHttp(OutputStream out, int code, String body, String sessionId, String protoVersion) throws Exception {
        byte[] b = body.getBytes(StandardCharsets.UTF_8);
        String statusText;
        switch (code) {
            case 200: statusText = "OK"; break;
            case 202: statusText = "Accepted"; break;
            case 204: statusText = "No Content"; break;
            case 401: statusText = "Unauthorized"; break;
            case 404: statusText = "Not Found"; break;
            case 405: statusText = "Method Not Allowed"; break;
            default: statusText = "Error"; break;
        }
        StringBuilder head = new StringBuilder();
        head.append("HTTP/1.1 ").append(code).append(" ").append(statusText).append("\r\n");
        head.append("Content-Type: application/json; charset=utf-8\r\n");
        head.append("Cache-Control: no-store\r\n");
        head.append("Access-Control-Allow-Origin: *\r\n");
        head.append("Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n");
        head.append("Access-Control-Allow-Headers: Content-Type, Authorization, Mcp-Session-Id, Last-Event-ID, MCP-Protocol-Version, Accept\r\n");
        head.append("Access-Control-Expose-Headers: Mcp-Session-Id, MCP-Protocol-Version\r\n");
        if (protoVersion != null && !protoVersion.isEmpty()) {
            head.append("MCP-Protocol-Version: ").append(protoVersion).append("\r\n");
        }
        if (sessionId != null && !sessionId.isEmpty()) {
            head.append("Mcp-Session-Id: ").append(sessionId).append("\r\n");
        }
        if (code == 405) {
            head.append("Allow: POST, DELETE, OPTIONS\r\n");
        }
        head.append("Content-Length: ").append(b.length).append("\r\n");
        head.append("Connection: close\r\n\r\n");
        out.write(head.toString().getBytes(StandardCharsets.UTF_8));
        if (b.length > 0) out.write(b);
        out.flush();
    }

    // ==================== MCP JSON-RPC 2.0 DISPATCHER ====================

    private JSONObject handleJsonRpc(JSONObject req, String clientName) {
        boolean hasId = req.has("id") && !req.isNull("id");
        Object id = hasId ? req.opt("id") : null;
        String method = req.optString("method", "");
        JSONObject params = req.optJSONObject("params");
        if (params == null) params = new JSONObject();

        if (!hasId || method.startsWith("notifications/")) {
            return null;
        }

        try {
            switch (method) {
                case "initialize": {
                    String asked = params.optString("protocolVersion", PROTOCOL_VERSIONS[0]);
                    JSONObject res = new JSONObject();
                    res.put("protocolVersion", negotiateProtocol(asked));
                    JSONObject caps = new JSONObject();
                    caps.put("tools", new JSONObject().put("listChanged", false));
                    caps.put("resources", new JSONObject().put("subscribe", false).put("listChanged", false));
                    caps.put("prompts", new JSONObject().put("listChanged", false));
                    res.put("capabilities", caps);
                    res.put("serverInfo", new JSONObject()
                        .put("name", "forgemesh-studio-mcp")
                        .put("title", "ForgeMesh Studio")
                        .put("version", APP_VERSION));
                    res.put("instructions", AI_INSTRUCTIONS);
                    return rpcOk(id, res);
                }
                case "ping":
                    return rpcOk(id, new JSONObject());
                case "tools/list":
                    return rpcOk(id, new JSONObject().put("tools", buildToolsList()));
                case "prompts/list":
                    return rpcOk(id, new JSONObject().put("prompts", new JSONArray()));
                case "resources/list": {
                    JSONArray resources = new JSONArray();
                    resources.put(new JSONObject()
                        .put("uri", "forgemesh://scene/hierarchy")
                        .put("name", "Current 3D Scene Hierarchy")
                        .put("mimeType", "application/json"));
                    resources.put(new JSONObject()
                        .put("uri", "forgemesh://scene/lighting")
                        .put("name", "Studio Lighting & Render Settings")
                        .put("mimeType", "application/json"));
                    resources.put(new JSONObject()
                        .put("uri", "forgemesh://scene/rig")
                        .put("name", "Armature & Bone Hierarchy")
                        .put("mimeType", "application/json"));
                    resources.put(new JSONObject()
                        .put("uri", "forgemesh://scene/timeline")
                        .put("name", "Animation Timeline & Keyframes")
                        .put("mimeType", "application/json"));
                    return rpcOk(id, new JSONObject().put("resources", resources));
                }
                case "resources/read": {
                    String uri = params.optString("uri", "");
                    String json = null;
                    if ("forgemesh://scene/hierarchy".equals(uri)) {
                        json = runOnMain(NativeBridge::getSceneHierarchyJson);
                    } else if ("forgemesh://scene/lighting".equals(uri)) {
                        json = runOnMain(NativeBridge::getLightingJson);
                    } else if ("forgemesh://scene/rig".equals(uri)) {
                        json = runOnMain(NativeBridge::getRigJson);
                    } else if ("forgemesh://scene/timeline".equals(uri)) {
                        json = runOnMain(NativeBridge::getTimelineJson);
                    } else {
                        return rpcError(id, -32602, "Unknown resource URI: " + uri);
                    }
                    JSONArray contents = new JSONArray().put(new JSONObject()
                        .put("uri", uri)
                        .put("mimeType", "application/json")
                        .put("text", json != null ? json : "{}"));
                    return rpcOk(id, new JSONObject().put("contents", contents));
                }
                case "tools/call": {
                    String toolName = params.optString("name", "");
                    JSONObject args = params.optJSONObject("arguments");
                    if (args == null) args = new JSONObject();
                    pushLog((clientName != null ? clientName : "MCP") + " -> " + toolName);
                    return rpcOk(id, executeTool(toolName, args));
                }
                default:
                    return rpcError(id, -32601, "Method not found: " + method);
            }
        } catch (Exception e) {
            return rpcError(id, -32603, "Internal error: " + e.getMessage());
        }
    }

    // ==================== TOOL EXECUTION ====================

    private JSONObject executeTool(String name, JSONObject args) throws Exception {
        switch (name) {
            // ---------- 1. INSPECTION & VISUAL FEEDBACK ----------
            case "get_scene_info": {
                String info = runOnMain(() -> {
                    try {
                        JSONObject out = new JSONObject();
                        out.put("hierarchy", new JSONObject(NativeBridge.getSceneHierarchyJson()));
                        out.put("lighting", new JSONObject(NativeBridge.getLightingJson()));
                        out.put("timeline", new JSONObject(NativeBridge.getTimelineJson()));
                        out.put("rig", new JSONObject(NativeBridge.getRigJson()));
                        out.put("gpu_backend", NativeBridge.wgpuBackendInfo());
                        return out.toString(2);
                    } catch (Exception e) {
                        return NativeBridge.getSceneHierarchyJson();
                    }
                });
                return textToolResult(info != null ? info : "{}", false);
            }
            case "get_rig_info": {
                String rig = runOnMain(NativeBridge::getRigJson);
                return textToolResult(rig != null ? rig : "{}", false);
            }
            case "get_timeline_info": {
                String tl = runOnMain(NativeBridge::getTimelineJson);
                return textToolResult(tl != null ? tl : "{}", false);
            }
            case "get_session_info": {
                JSONObject out = new JSONObject();
                out.put("app", "ForgeMesh Studio");
                out.put("version", APP_VERSION);
                out.put("protocol", PROTOCOL_VERSIONS[0]);
                out.put("remote_connected", remoteConnected);
                out.put("local_enabled", localEnabled);
                out.put("active_clients", getActiveClientCount());
                out.put("mcp_url", getPublicMcpUrl());
                out.put("openapi_url", getOpenApiUrl());
                String gpu = runOnMain(NativeBridge::wgpuBackendInfo);
                out.put("gpu_backend", gpu != null ? gpu : "unknown");
                return textToolResult(out.toString(2), false);
            }
            case "screenshot":
            case "render_snapshot": {
                return captureScreenshot(args);
            }

            // ---------- 2. NATIVE 3D CREATION ----------
            case "add_primitive": {
                String prim = args.optString("type", "cube").toLowerCase(Locale.US);
                String actionId = mapPrimitiveAction(prim);
                String customName = args.optString("name", "");
                boolean hasTransform = hasTransformArgs(args);
                boolean hasMat = hasMaterialArgs(args);
                boolean smooth = args.optBoolean("smooth", false);
                String msg = runOnMain(() -> {
                    String r = NativeBridge.dispatchAction(actionId);
                    if (r != null && r.startsWith("ERR:")) return r;
                    long newId = findNewestObjectId();
                    if (newId > 0) {
                        NativeBridge.selectObject(newId);
                        if (!customName.isEmpty()) NativeBridge.renameObject(newId, customName);
                        if (hasTransform) applyTransformArgs(newId, args);
                        if (hasMat) applyMaterialArgs(newId, args);
                        if (smooth) NativeBridge.dispatchAction("shade_smooth");
                        if (liveWatchEnabled) {
                            aiFocusOnMain(newId, "move", true, null);
                            host.onAiStepStatus("AI: Created " + (!customName.isEmpty() ? customName : prim));
                        }
                    }
                    host.onSceneMutated(liveWatchEnabled ? null : "MCP: " + r);
                    return r + (newId > 0 ? " (id=" + newId + ")" : "");
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "create_mesh": {
                return execNativeJson("create_mesh", args);
            }
            case "create_loft": {
                JSONObject copy = new JSONObject(args.toString());
                if (copy.has("cap_start") && !copy.has("cap_bottom")) copy.put("cap_bottom", copy.optBoolean("cap_start", true));
                if (copy.has("cap_end") && !copy.has("cap_top")) copy.put("cap_top", copy.optBoolean("cap_end", true));
                return execNativeJson("create_loft", copy);
            }
            case "create_lathe": {
                return execNativeJson("create_lathe", args);
            }
            case "create_sweep": {
                return execNativeJson("create_sweep", args);
            }
            case "create_extrude_2d": {
                return execNativeJson("create_extrude_2d", args);
            }
            case "boolean_op": {
                return execNativeJson("boolean_op", args);
            }
            case "modifier_stack": {
                return execNativeJson("modifier", args);
            }
            case "edit_elements": {
                return execNativeJson("edit_elements", args);
            }
            case "sculpt_dab": {
                return execNativeJson("sculpt_dab", args);
            }
            case "paint_uv": {
                return execNativeJson("paint_uv", args);
            }
            case "voxel_ops": {
                return execNativeJson("voxel_ops", args);
            }
            case "create_sdf_sculpt": {
                return execNativeJson("create_sdf_sculpt", args);
            }
            case "inspect_bounds": {
                return execNativeJson("inspect_bounds", args);
            }
            case "frame_scene": {
                return execNativeJson("frame_scene", args);
            }
            case "set_parent": {
                return execNativeJson("set_parent", args);
            }
            case "add_camera": {
                return execNativeJson("add_camera", args);
            }
            case "add_light": {
                return execNativeJson("add_light", args);
            }
            case "set_camera_pov": {
                return execNativeJson("set_camera_pov", args);
            }
            case "set_texture_image": {
                return execNativeJson("set_texture_image", args);
            }

            // ---------- 3. OBJECT & POLY EDITING ----------
            case "edit_object": {
                String op = args.optString("operation", "").toLowerCase(Locale.US);
                long oid = args.optLong("id", 0);
                String msg = runOnMain(() -> {
                    if (oid > 0 && !"toggle_select".equals(op)) NativeBridge.selectObject(oid);
                    String res;
                    switch (op) {
                        case "select":
                            res = oid > 0 ? "Selected #" + oid : "ERR: id required";
                            break;
                        case "toggle_select":
                            res = NativeBridge.toggleSelectObject(oid) != 0 ? "Toggled selection #" + oid : "ERR: not found";
                            break;
                        case "select_all":
                            NativeBridge.selectAllObjects();
                            res = "Selected all objects";
                            break;
                        case "clear_selection":
                            NativeBridge.clearSelection();
                            res = "Cleared selection";
                            break;
                        case "duplicate": {
                            String r = NativeBridge.dispatchAction("duplicate");
                            long newId = findNewestObjectId();
                            if (newId > 0) {
                                NativeBridge.selectObject(newId);
                                if (args.has("name")) NativeBridge.renameObject(newId, args.optString("name"));
                                if (hasTransformArgs(args)) applyTransformArgs(newId, args);
                                if (hasMaterialArgs(args)) applyMaterialArgs(newId, args);
                            }
                            res = r + (newId > 0 ? " (id=" + newId + ")" : "");
                            break;
                        }
                        case "delete":
                            res = NativeBridge.dispatchAction("delete_obj");
                            break;
                        case "rename":
                            res = NativeBridge.renameObject(oid, args.optString("name", "Object")) != 0
                                ? "Renamed #" + oid : "ERR: Rename failed";
                            break;
                        case "toggle_visibility":
                            res = NativeBridge.toggleVisibility(oid) != 0 ? "Toggled visibility #" + oid : "ERR: not found";
                            break;
                        case "join_all":
                            res = NativeBridge.dispatchAction("join_all");
                            break;
                        case "center_origin":
                            res = NativeBridge.dispatchAction("center_origin");
                            break;
                        case "drop_to_floor":
                            res = NativeBridge.dispatchAction("drop_to_floor");
                            break;
                        case "clear_scene":
                            res = clearSceneOnMain();
                            break;
                        case "shade_smooth":
                            res = NativeBridge.dispatchAction("shade_smooth");
                            break;
                        case "shade_flat":
                            res = NativeBridge.dispatchAction("shade_flat");
                            break;
                        case "shader_cycle":
                            res = NativeBridge.dispatchAction("mat_shader_cycle");
                            break;
                        case "emission_toggle":
                            res = NativeBridge.dispatchAction("mat_emission_toggle");
                            break;
                        case "mat_scale_up":
                            res = NativeBridge.dispatchAction("mat_scale_up");
                            break;
                        case "mat_scale_down":
                            res = NativeBridge.dispatchAction("mat_scale_down");
                            break;
                        case "update":
                        case "": {
                            StringBuilder sb = new StringBuilder();
                            if (oid > 0) {
                                float[] preTx = (liveWatchEnabled && hasTransformArgs(args)) ? readObjectTransform(oid) : null;
                                if (args.has("name")) { NativeBridge.renameObject(oid, args.optString("name")); sb.append("renamed "); }
                                if (hasTransformArgs(args)) {
                                    applyTransformArgs(oid, args);
                                    sb.append("transformed ");
                                    if (liveWatchEnabled) {
                                        String gzTool = pickGizmoToolForArgs(args);
                                        aiFocusOnMain(oid, gzTool, false, preTx);
                                        host.onAiStepStatus("AI: " + ("rotate".equals(gzTool) ? "Rotating #" : ("scale".equals(gzTool) ? "Scaling #" : "Moving #")) + oid);
                                    }
                                }
                                if (hasMaterialArgs(args)) { applyMaterialArgs(oid, args); sb.append("material "); }
                                if (args.has("shader") || args.has("shader_scale") || args.has("emissive") || args.has("smooth_shaded") || args.has("smooth")) {
                                    try {
                                        JSONObject mReq = normalizeNativeArgs("set_material_ex", args);
                                        mReq.put("id", oid);
                                        NativeBridge.execJson(mReq.toString());
                                        sb.append("shader/shading ");
                                    } catch (Exception ignored) {}
                                }
                            }
                            res = sb.length() > 0 ? "Updated #" + oid + " (" + sb.toString().trim() + ")" : "ERR: specify operation or fields";
                            break;
                        }
                        default:
                            res = NativeBridge.dispatchAction(op);
                            break;
                    }
                    host.onSceneMutated(null);
                    return res;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "mesh_edit": {
                String op = args.optString("operation", "").toLowerCase(Locale.US);
                long oid = args.optLong("id", 0);
                int repeat = Math.max(1, Math.min(5, args.optInt("repeat", 1)));
                if (op.isEmpty()) return textToolResult("ERR: operation is required", true);
                String msg = runOnMain(() -> {
                    if (oid > 0) NativeBridge.selectObject(oid);
                    String last = "";
                    for (int i = 0; i < repeat; i++) {
                        last = NativeBridge.dispatchAction(op);
                        if (last != null && last.startsWith("ERR:")) break;
                    }
                    host.onSceneMutated("MCP: " + last);
                    return repeat > 1 ? (last + " (x" + repeat + ")") : last;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }

            // ---------- 4. HUMAN VIEWPORT, MODE, BRUSH, KNIFE, VOXEL ----------
            case "set_mode": {
                String mode = args.optString("mode", "").toLowerCase(Locale.US);
                String sub = args.optString("sub_select", "").toLowerCase(Locale.US);
                String shading = args.optString("shading", "").toLowerCase(Locale.US);
                String tool = args.optString("tool", "").toLowerCase(Locale.US);
                boolean toggleSym = args.optBoolean("toggle_symmetry_x", false);
                String msg = runOnMain(() -> {
                    StringBuilder sb = new StringBuilder();
                    if (!mode.isEmpty()) {
                        String mAction = mode.startsWith("mode_") ? mode : "mode_" + mode;
                        sb.append(NativeBridge.dispatchAction(mAction)).append("; ");
                    }
                    if (!sub.isEmpty()) {
                        String sAction = sub.startsWith("sub_") ? sub : "sub_" + sub;
                        sb.append(NativeBridge.dispatchAction(sAction)).append("; ");
                    }
                    if (!shading.isEmpty()) {
                        String shAction = shading.startsWith("shade_mode_") ? shading : "shade_mode_" + shading;
                        sb.append(NativeBridge.dispatchAction(shAction)).append("; ");
                    }
                    if (!tool.isEmpty()) {
                        sb.append(NativeBridge.dispatchAction(tool)).append("; ");
                    }
                    if (toggleSym) {
                        sb.append(NativeBridge.dispatchAction("toggle_sym_x")).append("; ");
                    }
                    host.onSceneMutated(null);
                    return sb.length() > 0 ? sb.toString().trim() : "No mode change requested";
                });
                return textToolResult(msg, msg.contains("ERR:"));
            }
            case "viewport_stroke": {
                String mode = args.optString("mode", "").toLowerCase(Locale.US);
                String tool = args.optString("tool", "").toLowerCase(Locale.US);
                JSONArray pts = args.optJSONArray("points");
                boolean confirmKnife = args.optBoolean("confirm_knife", false);
                float aspect = (float) args.optDouble("aspect", 1.3333);
                if (pts == null || pts.length() < 1) {
                    return textToolResult("ERR: points array of [ndcX, ndcY] (-1..1) is required", true);
                }
                String msg = runOnMain(() -> {
                    if (!mode.isEmpty()) {
                        NativeBridge.dispatchAction(mode.startsWith("mode_") ? mode : "mode_" + mode);
                    }
                    if (!tool.isEmpty()) {
                        NativeBridge.dispatchAction(tool);
                    }
                    float prevX = 0f, prevY = 0f;
                    int n = pts.length();
                    for (int i = 0; i < n; i++) {
                        JSONArray p = pts.optJSONArray(i);
                        if (p == null || p.length() < 2) continue;
                        float nx = (float) p.optDouble(0, 0.0);
                        float ny = (float) p.optDouble(1, 0.0);
                        int phase = (i == 0) ? 0 : (i == n - 1 ? 2 : 1);
                        float dxPx = (i == 0) ? 0f : (nx - prevX) * 400f;
                        float dyPx = (i == 0) ? 0f : (ny - prevY) * 400f;
                        NativeBridge.viewportTouch(phase, nx, ny, dxPx, dyPx, aspect);
                        prevX = nx;
                        prevY = ny;
                    }
                    String extra = "";
                    if (confirmKnife) {
                        extra = " -> " + NativeBridge.dispatchAction("knife_confirm");
                    }
                    host.onSceneMutated("MCP: viewport stroke (" + n + " pts)");
                    return "Applied viewport stroke (" + n + " points)" + extra;
                });
                return textToolResult(msg, msg.contains("ERR:"));
            }
            case "set_camera": {
                if (args.has("yaw_deg") || args.has("pitch_deg") || args.has("distance") || args.has("target") || args.has("fov_deg")) {
                    return execNativeJson("set_camera_exact", args);
                }
                String preset = args.optString("preset", "").toLowerCase(Locale.US);
                float dx = (float) args.optDouble("yaw", 0.0);
                float dy = (float) args.optDouble("pitch", 0.0);
                float zoom = (float) args.optDouble("zoom", 0.0);
                float panX = (float) args.optDouble("pan_x", 0.0);
                float panY = (float) args.optDouble("pan_y", 0.0);
                String msg = runOnMain(() -> {
                    String r = "Camera updated";
                    if (!preset.isEmpty()) {
                        if ("side".equals(preset) || "right".equals(preset)) {
                            r = NativeBridge.dispatchAction("cam_right");
                        } else if ("top".equals(preset)) {
                            r = NativeBridge.dispatchAction("cam_top");
                        } else if ("front".equals(preset)) {
                            r = NativeBridge.dispatchAction("cam_front");
                        } else if ("reset".equals(preset)) {
                            r = NativeBridge.dispatchAction("reset_camera");
                        } else {
                            NativeBridge.dispatchAction("cam_front");
                            NativeBridge.orbitCamera(35.0f, -20.0f, 0.0f);
                            r = "Isometric View";
                        }
                    }
                    if (dx != 0f || dy != 0f || zoom != 0f) {
                        NativeBridge.orbitCamera(dx, dy, zoom);
                    }
                    if (panX != 0f || panY != 0f) {
                        NativeBridge.panCamera(panX, panY);
                    }
                    host.onSceneMutated(null);
                    return r;
                });
                return textToolResult(msg, false);
            }

            // ---------- 5. UV, RIGGING, ANIMATION, LIGHTING ----------
            case "uv_edit": {
                String op = args.optString("operation", "").toLowerCase(Locale.US);
                long oid = args.optLong("id", 0);
                boolean hasUvTx = args.has("du") || args.has("dv") || args.has("rot_deg") || args.has("scale");
                String msg = runOnMain(() -> {
                    if (oid > 0) NativeBridge.selectObject(oid);
                    StringBuilder sb = new StringBuilder();
                    if (!op.isEmpty()) {
                        String act = op.startsWith("uv_") ? op : "uv_" + op;
                        sb.append(NativeBridge.dispatchAction(act)).append("; ");
                    }
                    if (hasUvTx) {
                        int ok = NativeBridge.transformUv(
                            (float) args.optDouble("du", 0.0),
                            (float) args.optDouble("dv", 0.0),
                            (float) args.optDouble("rot_deg", 0.0),
                            (float) args.optDouble("scale", 1.0));
                        sb.append(ok != 0 ? "UV transformed" : "ERR: UV transform failed");
                    }
                    host.onSceneMutated(null);
                    return sb.length() > 0 ? sb.toString().trim() : "No UV op specified";
                });
                return textToolResult(msg, msg.contains("ERR:"));
            }
            case "rig_control": {
                String op = args.optString("operation", "").toLowerCase(Locale.US);
                long oid = args.optLong("id", 0);
                int boneIdx = args.optInt("bone_index", -1);
                String msg = runOnMain(() -> {
                    if (oid > 0) NativeBridge.selectObject(oid);
                    String r;
                    if ("select_bone".equals(op) && boneIdx >= 0) {
                        r = NativeBridge.selectBone(boneIdx) != 0 ? "Selected bone #" + boneIdx : "ERR: Bone not found";
                    } else if ("set_bone_pose".equals(op) && boneIdx >= 0) {
                        r = NativeBridge.setBonePose(boneIdx,
                            (float) args.optDouble("rx", 0.0),
                            (float) args.optDouble("ry", 0.0),
                            (float) args.optDouble("rz", 0.0)) != 0
                            ? "Posed bone #" + boneIdx : "ERR: Pose failed";
                    } else if ("set_bone_tail".equals(op) && boneIdx >= 0) {
                        r = NativeBridge.setBoneTail(boneIdx,
                            (float) args.optDouble("tx", 0.0),
                            (float) args.optDouble("ty", 0.0),
                            (float) args.optDouble("tz", 0.0)) != 0
                            ? "Updated bone #" + boneIdx + " tail" : "ERR: Tail update failed";
                    } else if (!op.isEmpty()) {
                        r = NativeBridge.dispatchAction(op);
                    } else {
                        r = "ERR: operation required";
                    }
                    host.onSceneMutated(null);
                    return r;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "animate_control": {
                String op = args.optString("operation", "").toLowerCase(Locale.US);
                long oid = args.optLong("id", 0);
                boolean hasFrame = args.has("frame");
                float frame = (float) args.optDouble("frame", 1.0);
                String msg = runOnMain(() -> {
                    if (oid > 0) NativeBridge.selectObject(oid);
                    StringBuilder sb = new StringBuilder();
                    if (hasFrame) {
                        NativeBridge.setFrame(frame);
                        sb.append("Frame=").append(frame).append("; ");
                        if (liveWatchEnabled) {
                            host.onAiStepStatus("AI: Keyframe f=" + Math.round(frame));
                        }
                    }
                    if (!op.isEmpty() && !"set_frame".equals(op)) {
                        String act = op.startsWith("anim_") ? op : "anim_" + op;
                        sb.append(NativeBridge.dispatchAction(act));
                    }
                    host.onSceneMutated(null);
                    return sb.length() > 0 ? sb.toString().trim() : "No animation op specified";
                });
                return textToolResult(msg, msg.contains("ERR:"));
            }
            case "lighting_control": {
                String op = args.optString("operation", "").toLowerCase(Locale.US);
                long lightId = args.optLong("light_id", 0);
                float delta = (float) args.optDouble("delta", 0.25);
                String msg = runOnMain(() -> {
                    String r;
                    if ("toggle_light".equals(op) && lightId > 0) {
                        r = NativeBridge.toggleLightEnabled(lightId) != 0 ? "Toggled light #" + lightId : "ERR: Light not found";
                    } else if ("cycle_color".equals(op) && lightId > 0) {
                        r = NativeBridge.cycleLightColor(lightId) != 0 ? "Cycled light #" + lightId + " color" : "ERR: Light not found";
                    } else if ("step_intensity".equals(op) && lightId > 0) {
                        r = NativeBridge.stepLightIntensity(lightId, delta) != 0 ? "Adjusted light #" + lightId + " intensity" : "ERR: Light not found";
                    } else if (!op.isEmpty()) {
                        r = NativeBridge.dispatchAction(op);
                    } else {
                        r = "ERR: operation required";
                    }
                    host.onSceneMutated(null);
                    return r;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }

            // ---------- 6. HISTORY, I/O, RAW ACTION, BATCH EXECUTE ----------
            case "history": {
                String op = args.optString("operation", "undo").toLowerCase(Locale.US);
                int steps = Math.max(1, Math.min(10, args.optInt("steps", 1)));
                String act = "redo".equals(op) ? "redo" : "undo";
                String msg = runOnMain(() -> {
                    String last = "";
                    for (int i = 0; i < steps; i++) {
                        last = NativeBridge.dispatchAction(act);
                    }
                    host.onSceneMutated("MCP: " + last);
                    return last;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "import_3d_model": {
                String filename = args.optString("filename", "model.obj");
                String b64 = args.optString("base64_data", "");
                boolean autoFit = args.has("auto_fit") ? args.optBoolean("auto_fit", true) : host.getAutoFitImports();
                if (b64.isEmpty()) return textToolResult("ERR: base64_data is required", true);
                byte[] bytes = Base64.decode(b64, Base64.DEFAULT);
                String msg = runOnMain(() -> {
                    String r = NativeBridge.importModel(filename, bytes, autoFit);
                    host.onSceneMutated("MCP: " + r);
                    return r;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "export_3d_model": {
                String fmt = args.optString("format", "obj").toLowerCase(Locale.US);
                String actionId = "export_" + fmt;
                String out = runOnMain(() -> {
                    String msg = NativeBridge.dispatchAction(actionId);
                    byte[] bytes = NativeBridge.getLastExportBytes();
                    if (bytes == null || bytes.length == 0) return "ERR: " + msg;
                    if ("obj".equals(fmt) || "fbx".equals(fmt) || "usda".equals(fmt)) {
                        return new String(bytes, StandardCharsets.UTF_8);
                    }
                    return Base64.encodeToString(bytes, Base64.NO_WRAP);
                });
                return textToolResult(out, out.startsWith("ERR:"));
            }
            case "run_action": {
                String actionId = args.optString("action", "");
                if (actionId.isEmpty()) return textToolResult("ERR: Missing action parameter", true);
                String msg = runOnMain(() -> {
                    String r = NativeBridge.dispatchAction(actionId);
                    host.onSceneMutated("MCP: " + r);
                    return r;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "batch_execute": {
                JSONArray steps = args.optJSONArray("steps");
                if (steps == null || steps.length() == 0) {
                    return textToolResult("ERR: steps array is required", true);
                }
                int limit = Math.min(steps.length(), 40);
                int defaultDelay = liveWatchEnabled ? liveWatchStepMs : 0;
                int stepDelayMs = Math.max(0, Math.min(600, args.has("step_delay_ms") ? args.optInt("step_delay_ms", defaultDelay) : defaultDelay));
                JSONArray results = new JSONArray();
                boolean anyErr = false;
                for (int i = 0; i < limit; i++) {
                    if (stepDelayMs > 0 && i > 0) {
                        try { Thread.sleep(stepDelayMs); } catch (InterruptedException ignored) {}
                    }
                    JSONObject step = steps.optJSONObject(i);
                    if (step == null) continue;
                    String tName = step.optString("tool", "");
                    if (tName.isEmpty() || "batch_execute".equals(tName)) continue;
                    JSONObject tArgs = step.optJSONObject("arguments");
                    if (tArgs == null) tArgs = new JSONObject();
                    if (liveWatchEnabled) {
                        final String stepHud = "AI [" + (i + 1) + "/" + limit + "] " + describeAiStep(tName, tArgs);
                        mainHandler.post(() -> host.onAiStepStatus(stepHud));
                    }
                    JSONObject stepRes = executeTool(tName, tArgs);
                    boolean err = stepRes.optBoolean("isError", false);
                    if (err) anyErr = true;
                    String txt = "";
                    JSONArray c = stepRes.optJSONArray("content");
                    if (c != null && c.length() > 0 && c.optJSONObject(0) != null) {
                        txt = c.optJSONObject(0).optString("text", "");
                    }
                    results.put(new JSONObject()
                        .put("step", i + 1)
                        .put("tool", tName)
                        .put("ok", !err)
                        .put("output", txt));
                }
                if (liveWatchEnabled) {
                    if (stepDelayMs > 0) {
                        try { Thread.sleep(Math.min(stepDelayMs, 220)); } catch (InterruptedException ignored) {}
                    }
                    flushTweensOnMain();
                    mainHandler.post(() -> host.onAiStepStatus(null));
                }
                JSONArray content = new JSONArray();
                content.put(new JSONObject().put("type", "text").put("text", results.toString(2)));

                String snapMode = args.optString("screenshot", "").toLowerCase(Locale.US);
                if ("quad".equals(snapMode) || "single".equals(snapMode)) {
                    JSONObject snapArgs = new JSONObject().put("mode", snapMode);
                    if (args.optBoolean("auto_frame", false)) snapArgs.put("auto_frame", true);
                    JSONObject snap = captureScreenshot(snapArgs);
                    JSONArray sc = snap.optJSONArray("content");
                    if (sc != null) {
                        for (int k = 0; k < sc.length(); k++) {
                            content.put(sc.get(k));
                        }
                    }
                }
                return new JSONObject().put("content", content).put("isError", anyErr);
            }

            // ---------- BACKWARD-COMPATIBLE ALIASES ----------
            case "select_object":
                return executeTool("edit_object", new JSONObject().put("operation", "select").put("id", args.optLong("id", 0)));
            case "delete_object":
                return executeTool("edit_object", new JSONObject().put("operation", "delete"));
            case "rename_object":
                return executeTool("edit_object", new JSONObject().put("operation", "rename").put("id", args.optLong("id", 0)).put("name", args.optString("name", "Object")));
            case "set_transform":
                return executeTool("edit_object", args.put("operation", "update"));
            case "set_material":
                return executeTool("edit_object", args.put("operation", "update"));
            case "clear_scene":
                return executeTool("edit_object", new JSONObject().put("operation", "clear_scene"));

            default:
                return execNativeJson(name, args);
        }
    }

    private JSONObject captureScreenshot(JSONObject args) throws Exception {
        String mode = args.optString("mode", "quad").toLowerCase(Locale.US);
        String camPreset = args.optString("camera_preset", "").toLowerCase(Locale.US);
        boolean hasOrbit = args.has("yaw") || args.has("pitch") || args.has("zoom");
        boolean autoFrame = args.optBoolean("auto_frame", false);
        long frameId = args.optLong("frame_id", 0);
        String actionId = "single".equals(mode) ? "render_snap" : "render_quad";

        final String[] statsHolder = new String[1];
        byte[] png = runOnMain(() -> {
            NativeBridge.execJson("{\"cmd\":\"flush_tweens\"}");
            if (autoFrame) {
                try {
                    JSONObject fReq = new JSONObject().put("cmd", "frame_scene");
                    if (frameId > 0) fReq.put("id", frameId);
                    NativeBridge.execJson(fReq.toString());
                } catch (Exception ignored) {}
            }
            if (!camPreset.isEmpty()) {
                if ("side".equals(camPreset) || "right".equals(camPreset)) NativeBridge.dispatchAction("cam_right");
                else if ("top".equals(camPreset)) NativeBridge.dispatchAction("cam_top");
                else if ("front".equals(camPreset)) NativeBridge.dispatchAction("cam_front");
                else if ("reset".equals(camPreset)) NativeBridge.dispatchAction("reset_camera");
                else {
                    NativeBridge.dispatchAction("cam_front");
                    NativeBridge.orbitCamera(35.0f, -20.0f, 0.0f);
                }
            }
            if (hasOrbit) {
                NativeBridge.orbitCamera(
                    (float) args.optDouble("yaw", 0.0),
                    (float) args.optDouble("pitch", 0.0),
                    (float) args.optDouble("zoom", 0.0));
            }
            String renderMsg = NativeBridge.dispatchAction(actionId);
            byte[] out = NativeBridge.getLastExportBytes();
            statsHolder[0] = renderMsg;
            return out;
        });

        if (png == null || png.length == 0) {
            return textToolResult("ERR: Screenshot render returned empty bytes (" + statsHolder[0] + ")", true);
        }
        JSONArray content = new JSONArray();
        content.put(new JSONObject()
            .put("type", "image")
            .put("data", Base64.encodeToString(png, Base64.NO_WRAP))
            .put("mimeType", "image/png"));
        content.put(new JSONObject()
            .put("type", "text")
            .put("text", "Captured " + mode + " studio screenshot (" + (png.length / 1024) + " KB) — " + statsHolder[0]));
        return new JSONObject().put("content", content).put("isError", false);
    }

    // ==================== TOOL DEFINITIONS (AI-EFFICIENT SCHEMA) ====================

    private JSONArray buildToolsList() throws Exception {
        JSONArray tools = new JSONArray();

        // 1. Inspection & Visual Feedback
        tools.put(toolDef("get_scene_info",
            "Get complete 3D scene hierarchy (objects, transforms, materials, modifiers, shape keys), lighting, timeline, rig, and GPU backend.",
            new JSONObject()));
        tools.put(toolDef("screenshot",
            "Render a real PNG screenshot of the live 3D scene so you can visually inspect your work. Use mode='quad' for a 4-view orthographic+3D sheet (Front/Side/Top/3D) or mode='single' for the active camera view.",
            new JSONObject()
                .put("mode", prop("string", "quad (4-view sheet, default) or single (current camera view)"))
                .put("camera_preset", prop("string", "Optional camera preset before snapping: front, side, top, iso, reset"))
                .put("yaw", prop("number", "Optional horizontal orbit delta before snapping"))
                .put("pitch", prop("number", "Optional vertical orbit delta before snapping"))
                .put("zoom", prop("number", "Optional zoom delta before snapping"))
                .put("auto_frame", prop("boolean", "Auto-frame camera to fit the scene/subject before snapping"))
                .put("frame_id", prop("integer", "Optional object ID to auto-frame when auto_frame=true"))));
        tools.put(toolDef("inspect_bounds",
            "Get exact world-space AABB (min, max, center, size), parent/children IDs, mesh stats, and UV resolution for one object or the entire scene.",
            new JSONObject()
                .put("id", prop("integer", "Optional object ID (omit to inspect full scene bounds + all visible objects)"))));
        tools.put(toolDef("frame_scene",
            "Auto-fit the camera target and distance to cleanly frame a specific object or the entire visible scene.",
            new JSONObject()
                .put("id", prop("integer", "Optional object ID (omit to frame full scene)"))
                .put("yaw_deg", prop("number", "Optional camera yaw degrees"))
                .put("pitch_deg", prop("number", "Optional camera pitch degrees"))
                .put("padding", prop("number", "Framing margin multiplier 0.7..3.5 (default 1.25)"))));
        tools.put(toolDef("get_rig_info", "Get current armature/bone hierarchy, poses, and tail positions.", new JSONObject()));
        tools.put(toolDef("get_timeline_info", "Get current animation frame, FPS, keyframes, and camera track.", new JSONObject()));
        tools.put(toolDef("get_session_info", "Get ForgeMesh Studio app version, active MCP clients, GPU backend, and tunnel URLs.", new JSONObject()));

        // 2. Native 3D Creation
        tools.put(toolDef("add_primitive",
            "Spawn a native 3D primitive with optional inline name, transform, PBR material, and smooth shading in 1 call.",
            new JSONObject()
                .put("type", prop("string", "cube, sphere, icosphere, cylinder, cone, torus, plane, circle, grid, monkey, gear, tube, stud_brick"))
                .put("name", prop("string", "Optional object name"))
                .put("px", prop("number", "Pos X")).put("py", prop("number", "Pos Y")).put("pz", prop("number", "Pos Z"))
                .put("rx", prop("number", "Rot X deg")).put("ry", prop("number", "Rot Y deg")).put("rz", prop("number", "Rot Z deg"))
                .put("sx", prop("number", "Scale X")).put("sy", prop("number", "Scale Y")).put("sz", prop("number", "Scale Z"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))
                .put("smooth", prop("boolean", "Enable smooth shading"))));
        tools.put(toolDef("create_loft",
            "Natively loft a closed manifold 3D mesh on-device from cross-section rings (ideal for blades, handles, limbs, armor, pipes) with inline PBR material.",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("rings", prop("array", "Array of rings; each ring is an array of [x,y,z] points of equal length"))
                .put("cap_start", prop("boolean", "Cap first ring (default true)"))
                .put("cap_end", prop("boolean", "Cap last ring (default true)"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))
                .put("smooth", prop("boolean", "Enable smooth shading"))));
        tools.put(toolDef("create_mesh",
            "Natively construct a custom 3D mesh directly in Rust (zero OBJ overhead) from JSON vertices and 0-based face indices with inline transform, PBR material, and procedural shader.",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("vertices", prop("array", "Array of [x,y,z] vertex coordinates"))
                .put("faces", prop("array", "Array of [i,j,k,...] 0-based vertex index tuples"))
                .put("position", prop("array", "[x,y,z]")).put("rotation", prop("array", "[rx,ry,rz] deg")).put("scale", prop("array", "[sx,sy,sz]"))
                .put("color", prop("array", "[r,g,b] 0..1")).put("metallic", prop("number", "0..1")).put("roughness", prop("number", "0..1"))
                .put("shader", prop("string", "solid, checker, brick, marble, wood, carbon")).put("shader_scale", prop("number", "0.5..24"))
                .put("smooth", prop("boolean", "Enable smooth shading"))));
        tools.put(toolDef("create_lathe",
            "Revolve a 2D [radius, y] profile around Y in pure Rust (vases, barrels, columns, helmets, wheels, bottles, pommels) in ~30 tokens.",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("profile", prop("array", "Array of [radius, y] points (>=2)"))
                .put("segments", prop("integer", "Radial segments 3..128 (default 24)"))
                .put("arc_deg", prop("number", "Revolve angle degrees 5..360 (default 360)"))
                .put("cap_ends", prop("boolean", "Cap open ends (default true)"))
                .put("position", prop("array", "[x,y,z]")).put("rotation", prop("array", "[rx,ry,rz] deg")).put("scale", prop("array", "[sx,sy,sz]"))
                .put("color", prop("array", "[r,g,b] 0..1")).put("metallic", prop("number", "0..1")).put("roughness", prop("number", "0..1"))
                .put("shader", prop("string", "solid, checker, brick, marble, wood, carbon")).put("smooth", prop("boolean", "Smooth shading"))));
        tools.put(toolDef("create_sweep",
            "Sweep a 2D cross-section profile (or circle via radius) along a 3D path with optional Catmull-Rom spline smoothing, per-point scales, and twist (curved blades, horns, pipes, cables, branches, handles).",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("path", prop("array", "Array of [x,y,z] 3D path control points (>=2)"))
                .put("profile", prop("array", "Optional 2D [u,v] cross-section points (omit for circular tube)"))
                .put("radius", prop("number", "Tube radius when profile is omitted (default 0.15)"))
                .put("profile_segments", prop("integer", "Circle segments when profile is omitted (default 12)"))
                .put("smooth_subdivs", prop("integer", "Catmull-Rom spline subdivisions per segment 0..16 (default 0)"))
                .put("scales", prop("array", "Optional per-path-point scale multipliers"))
                .put("twists_deg", prop("array", "Optional per-path-point twist angles in degrees"))
                .put("closed_path", prop("boolean", "Loop path end-to-start (default false)"))
                .put("cap_ends", prop("boolean", "Cap start/end (default true)"))
                .put("position", prop("array", "[x,y,z]")).put("rotation", prop("array", "[rx,ry,rz] deg")).put("scale", prop("array", "[sx,sy,sz]"))
                .put("color", prop("array", "[r,g,b] 0..1")).put("metallic", prop("number", "0..1")).put("roughness", prop("number", "0..1"))
                .put("shader", prop("string", "solid, checker, brick, marble, wood, carbon")).put("smooth", prop("boolean", "Smooth shading"))));
        tools.put(toolDef("create_extrude_2d",
            "Extrude any 2D [x,z] polygon along Y with optional multi-segment chamfer/bevel (sword guards, shields, plates, gears, emblems).",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("polygon", prop("array", "Array of [x,z] 2D polygon vertices (>=3)"))
                .put("depth", prop("number", "Extrusion height along Y (default 0.25)"))
                .put("bevel_size", prop("number", "Chamfer/bevel size (default 0)"))
                .put("bevel_segments", prop("integer", "Bevel smoothness 1..6 (default 2)"))
                .put("position", prop("array", "[x,y,z]")).put("rotation", prop("array", "[rx,ry,rz] deg")).put("scale", prop("array", "[sx,sy,sz]"))
                .put("color", prop("array", "[r,g,b] 0..1")).put("metallic", prop("number", "0..1")).put("roughness", prop("number", "0..1"))
                .put("shader", prop("string", "solid, checker, brick, marble, wood, carbon")).put("smooth", prop("boolean", "Smooth shading"))));
        tools.put(toolDef("create_sdf_sculpt",
            "Build smooth organic shapes, creatures, characters, or metaballs via Surface Nets SDF extraction from analytical primitives with smooth blending.",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("primitives", prop("array", "Array of {shape: sphere|ellipsoid|capsule|round_box|torus, op: union|smooth_union|subtract|smooth_subtract|intersect|smooth_intersect, blend_k, center, radius, radii, a, b, half_extents, round, major_r, minor_r}"))
                .put("resolution", prop("integer", "Surface Nets grid resolution 12..64 (default 32)"))
                .put("smooth_iters", prop("integer", "Post-extraction Laplacian smooth iterations 0..5 (default 1)"))
                .put("parent_id", prop("integer", "Optional parent object ID"))
                .put("position", prop("array", "[x,y,z]")).put("rotation", prop("array", "[rx,ry,rz] deg")).put("scale", prop("array", "[sx,sy,sz]"))
                .put("color", prop("array", "[r,g,b] 0..1")).put("metallic", prop("number", "0..1")).put("roughness", prop("number", "0..1"))
                .put("shader", prop("string", "solid, checker, brick, marble, wood, carbon")).put("smooth", prop("boolean", "Smooth shading (default true)"))));
        tools.put(toolDef("boolean_op",
            "Perform smooth watertight Surface Nets SDF Boolean (union, subtract, intersect) between any two objects by ID, with optional smooth_k fillet radius.",
            new JSONObject()
                .put("target_id", prop("integer", "Base object ID"))
                .put("cutter_id", prop("integer", "Cutter/second object ID"))
                .put("op", prop("string", "subtract (default), union, intersect"))
                .put("resolution", prop("integer", "Surface Nets SDF grid resolution 8..64 (default 28)"))
                .put("smooth_k", prop("number", "Optional smooth fillet blend radius 0..2.0 (default 0.0 = crisp)"))
                .put("keep_cutter", prop("boolean", "Keep cutter object after boolean (default false)"))
                .put("name", prop("string", "Optional new name for result"))));
        tools.put(toolDef("set_parent",
            "Attach an object as a child of another object (cycle-safe parent-child transform hierarchy), or pass parent_id=0/null to unparent.",
            new JSONObject()
                .put("id", prop("integer", "Child object ID (defaults to selected)"))
                .put("parent_id", prop("integer", "Parent object ID (0 or omit to unparent)"))));
        tools.put(toolDef("add_camera",
            "Spawn a real movable, parentable, and keyframe-animatable Camera object in the scene. Rendering (`render_snap` / `screenshot` single mode) renders directly from the active Camera object's POV.",
            new JSONObject()
                .put("name", prop("string", "Camera object name (default Camera)"))
                .put("position", prop("array", "World position [x,y,z]"))
                .put("rotation", prop("array", "Optional Euler rotation degrees [rx,ry,rz]"))
                .put("look_at", prop("array", "Optional target point [x,y,z] to aim the camera at"))
                .put("fov_deg", prop("number", "Vertical field of view in degrees 15..120 (default 45)"))
                .put("set_active", prop("boolean", "Make this the active render camera (default true)"))
                .put("parent_id", prop("integer", "Optional parent object ID"))));
        tools.put(toolDef("add_light",
            "Spawn a real movable, rotatable, parentable, and keyframe-animatable Light object (sun/point/spot/area) that dynamically drives both wgpu PBR viewport shading and software renders.",
            new JSONObject()
                .put("name", prop("string", "Light object name"))
                .put("kind", prop("string", "sun, point, spot, or area (default point)"))
                .put("position", prop("array", "World position [x,y,z]"))
                .put("rotation", prop("array", "Optional Euler rotation degrees [rx,ry,rz]"))
                .put("look_at", prop("array", "Optional target point [x,y,z]"))
                .put("color", prop("array", "Light RGB color [r,g,b] in 0..1"))
                .put("intensity", prop("number", "Light intensity 0..20 (default 2.4)"))
                .put("parent_id", prop("integer", "Optional parent object ID"))));
        tools.put(toolDef("set_texture_image",
            "Upload a custom 2D RGB image texture (base64 RGB8, up to 512x512) onto an object's UV map, or clear it with clear=true.",
            new JSONObject()
                .put("id", prop("integer", "Target object ID (default: selected)"))
                .put("width", prop("integer", "Image width in pixels (1..512)"))
                .put("height", prop("integer", "Image height in pixels (1..512)"))
                .put("rgb_b64", prop("string", "Base64-encoded RGB8 pixel bytes (width * height * 3)"))
                .put("clear", prop("boolean", "Set true to clear custom texture from object"))));
        tools.put(toolDef("set_camera_pov",
            "Toggle Blender-style Camera POV viewport mode (Numpad 0), switch active Camera object by camera_id, or align the active Camera object to the current viewport view.",
            new JSONObject()
                .put("enabled", prop("boolean", "true = view through active Camera object POV; false = free orbit viewport"))
                .put("camera_id", prop("integer", "Optional Camera object ID to make active"))
                .put("align_to_view", prop("boolean", "If true, snaps the active Camera object to match the current viewport"))));
        tools.put(toolDef("modifier_stack",
            "Blender-style non-destructive Modifier Stack: add, apply, toggle, remove, clear, or list modifiers on an object.",
            new JSONObject()
                .put("id", prop("integer", "Target object ID (defaults to selected)"))
                .put("action", prop("string", "add, apply, remove, toggle, clear, list"))
                .put("kind", prop("string", "mirror, subsurf, solidify, bevel, array_linear, array_radial, twist, taper, bend"))
                .put("axis", prop("string", "Mirror axis: x, y, or z"))
                .put("levels", prop("integer", "Subsurf levels 1..3"))
                .put("thickness", prop("number", "Solidify thickness"))
                .put("amount", prop("number", "Bevel amount"))
                .put("count", prop("integer", "Array count"))
                .put("step", prop("number", "Linear array step X"))
                .put("radius", prop("number", "Radial array radius"))
                .put("angle", prop("number", "Twist or Bend angle in degrees"))
                .put("factor", prop("number", "Taper factor"))
                .put("index", prop("integer", "Modifier index for remove/toggle"))));
        tools.put(toolDef("edit_elements",
            "Blender bmesh-style exact topology editing: select faces by indices, normal direction (top/bottom/front/back/left/right/normal), or bounding box, then extrude, inset, bevel, transform, delete, deform, merge_with, or duplicate.",
            new JSONObject()
                .put("id", prop("integer", "Target object ID (defaults to selected)"))
                .put("select_by", prop("string", "all, top, bottom, front, back, left, right, normal, box, indices"))
                .put("face_indices", prop("array", "Explicit 0-based face indices"))
                .put("normal", prop("array", "Target normal [nx,ny,nz] when select_by='normal'"))
                .put("normal_dot", prop("number", "Dot-product threshold (default 0.5)"))
                .put("box_min", prop("array", "[x,y,z] min when select_by='box'"))
                .put("box_max", prop("array", "[x,y,z] max when select_by='box'"))
                .put("op", prop("string", "extrude, inset, bevel, translate, scale, rotate, delete_faces, subdivide, poke, solidify, smooth, twist, taper, bend, flip_normals, mirror, drop_to_floor, center_origin, merge_with, duplicate"))
                .put("distance", prop("number", "Extrude/poke distance"))
                .put("ratio", prop("number", "Inset ratio 0.02..0.92"))
                .put("amount", prop("number", "Bevel amount"))
                .put("delta", prop("array", "[dx,dy,dz] for translate/duplicate"))
                .put("scale_xyz", prop("array", "[sx,sy,sz] for scale"))
                .put("rot_deg", prop("array", "[rx,ry,rz] for rotate"))
                .put("other_id", prop("integer", "Other object ID for merge_with"))
                .put("name", prop("string", "Name for duplicate"))));
        tools.put(toolDef("sculpt_dab",
            "Apply a direct 3D world-space sculpt brush dab (clay, grab, inflate, crease, smooth, flatten) with optional X symmetry.",
            new JSONObject()
                .put("id", prop("integer", "Target object ID"))
                .put("kind", prop("string", "clay, grab, inflate, crease, smooth, flatten"))
                .put("center", prop("array", "3D brush center [x,y,z]"))
                .put("delta", prop("array", "3D drag delta [dx,dy,dz] for grab"))
                .put("radius", prop("number", "Brush radius (default 0.45)"))
                .put("strength", prop("number", "Brush strength -2..2 (negative inverts)"))
                .put("sym_x", prop("boolean", "Mirror across X axis"))));
        tools.put(toolDef("paint_uv",
            "Paint or procedurally texture an object's 2D UV TextureCanvas (up to 512x512): resize, circle, line, rect, gradient, noise (fBM weathering/grain), checker, or fill.",
            new JSONObject()
                .put("id", prop("integer", "Target object ID (defaults to selected)"))
                .put("op", prop("string", "circle (default), line, rect, gradient, noise, checker, fill, or resize"))
                .put("resolution", prop("integer", "Optional square canvas resolution 16..512 (e.g. 256 or 512)"))
                .put("width", prop("integer", "Optional canvas width 16..512"))
                .put("height", prop("integer", "Optional canvas height 16..512"))
                .put("uv", prop("array", "[u, v] in 0..1 for circle"))
                .put("uv0", prop("array", "[u, v] start for line")).put("uv1", prop("array", "[u, v] end for line"))
                .put("uv_min", prop("array", "[u, v] min for rect")).put("uv_max", prop("array", "[u, v] max for rect"))
                .put("radius", prop("number", "Brush/line radius in UV space"))
                .put("color", prop("array", "Primary [r, g, b] in 0..1"))
                .put("color_b", prop("array", "Secondary [r, g, b] for gradient/noise/checker"))
                .put("vertical", prop("boolean", "Vertical gradient (default true)"))
                .put("scale", prop("number", "Noise frequency scale 1..64 (default 8)"))
                .put("cells", prop("integer", "Checkerboard cells 2..64 (default 8)"))
                .put("opacity", prop("number", "0.01..1.0"))));
        tools.put(toolDef("voxel_ops",
            "Build LEGO/stud voxel structures directly on the 3D voxel grid (add, remove, fill_box, clear, rebuild).",
            new JSONObject()
                .put("op", prop("string", "add, remove, fill_box, clear, rebuild"))
                .put("pos", prop("array", "[x,y,z] integer grid cell"))
                .put("min", prop("array", "[x,y,z] min for fill_box"))
                .put("max", prop("array", "[x,y,z] max for fill_box"))
                .put("color", prop("array", "[r,g,b] 0..1"))
                .put("stud", prop("boolean", "Add top LEGO stud (default true)"))
                .put("name", prop("string", "Object name when op='rebuild'"))));

        // 3. Object & Poly Editing
        tools.put(toolDef("edit_object",
            "Select, transform, set PBR material, rename, duplicate, delete, toggle visibility, join_all, center_origin, drop_to_floor, clear_scene, or change shading/shader on objects.",
            new JSONObject()
                .put("operation", prop("string", "update, select, toggle_select, select_all, clear_selection, duplicate, delete, rename, toggle_visibility, join_all, center_origin, drop_to_floor, clear_scene, shade_smooth, shade_flat, shader_cycle, emission_toggle, mat_scale_up, mat_scale_down"))
                .put("id", prop("integer", "Target object ID"))
                .put("name", prop("string", "New name"))
                .put("px", prop("number", "Pos X")).put("py", prop("number", "Pos Y")).put("pz", prop("number", "Pos Z"))
                .put("rx", prop("number", "Rot X deg")).put("ry", prop("number", "Rot Y deg")).put("rz", prop("number", "Rot Z deg"))
                .put("sx", prop("number", "Scale X")).put("sy", prop("number", "Scale Y")).put("sz", prop("number", "Scale Z"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))
                .put("smooth", prop("boolean", "Smooth shading toggle"))));
        tools.put(toolDef("mesh_edit",
            "Run any poly-modeling, deform, modifier stack, retopology, shape key, or CAD boolean operation on an object.",
            new JSONObject()
                .put("id", prop("integer", "Optional object ID to select first"))
                .put("operation", prop("string", "Poly: extrude, inset, bevel, loop_cut, poke, smooth, triangulate, flip_normals, delete_face, mirror_x | Deform: deform_bend, deform_taper, deform_twist | ShapeKeys: shapekey_add_inflate, shapekey_add_taper, shapekey_add_twist | Modifiers: mod_subsurf, mod_solidify, mod_mirror_y, mod_mirror_z, mod_array_linear, mod_array_radial, mod_stack_add_bevel, mod_stack_add_mirror, mod_stack_add_solidify, mod_stack_add_subsurf, mod_stack_add_array | Retopo: retopo_remesh, retopo_decimate, retopo_quad, retopo_relax, retopo_weld, sculpt_remesh | CAD: cad_union, cad_subtract, cad_intersect"))
                .put("repeat", prop("integer", "Repeat count 1..5 (default 1)"))));

        // 4. Human Viewport & Camera
        tools.put(toolDef("set_mode",
            "Switch studio workspace mode, sub-selection mode, viewport shading, active tool, or X symmetry.",
            new JSONObject()
                .put("mode", prop("string", "object, edit, sculpt, uv, paint, rig, animate, voxel, render"))
                .put("sub_select", prop("string", "vert, edge, face"))
                .put("shading", prop("string", "solid, wire, matcap, xray"))
                .put("tool", prop("string", "Optional active tool (e.g. knife, brush_grab, brush_inflate, brush_crease, brush_flatten, brush_smooth, paint_gold, paint_red, paint_teal, paint_charcoal, paint_silver, paint_white, paint_fill, voxel, voxel_remove)"))
                .put("toggle_symmetry_x", prop("boolean", "Toggle X mirror symmetry"))));
        tools.put(toolDef("viewport_stroke",
            "Simulate a human finger/stylus stroke on the 3D viewport for sculpting, knife cuts, vertex painting, or voxel sculpting.",
            new JSONObject()
                .put("mode", prop("string", "Optional mode: sculpt, edit, paint, voxel"))
                .put("tool", prop("string", "Optional tool: brush_grab, brush_inflate, brush_crease, brush_flatten, brush_smooth, knife, paint_gold, paint_red, paint_teal, paint_charcoal, voxel, voxel_remove"))
                .put("points", prop("array", "Array of [ndcX, ndcY] coordinates in -1..1 range"))
                .put("confirm_knife", prop("boolean", "Call knife_confirm after stroke (for knife cuts)"))));
        tools.put(toolDef("set_camera",
            "Jump to a camera preset or orbit/pan/zoom the viewport camera.",
            new JSONObject()
                .put("preset", prop("string", "front, side/right, top, iso, reset"))
                .put("yaw", prop("number", "Horizontal orbit delta"))
                .put("pitch", prop("number", "Vertical orbit delta"))
                .put("zoom", prop("number", "Zoom delta"))
                .put("pan_x", prop("number", "Horizontal pan"))
                .put("pan_y", prop("number", "Vertical pan"))));

        // 5. UV, Rigging, Animation, Lighting
        tools.put(toolDef("uv_edit",
            "Unwrap, pack, flip, rotate, or transform UVs on the selected object.",
            new JSONObject()
                .put("id", prop("integer", "Optional object ID"))
                .put("operation", prop("string", "uv_smart, uv_planar, uv_cyl, uv_sphere, uv_pack, uv_checker, uv_flip_u, uv_rot_90"))
                .put("du", prop("number", "UV translate U")).put("dv", prop("number", "UV translate V"))
                .put("rot_deg", prop("number", "UV rotate degrees")).put("scale", prop("number", "UV scale"))));
        tools.put(toolDef("rig_control",
            "Build, bind, pose, and control armatures, humanoid rigs, bones, and 2-bone IK.",
            new JSONObject()
                .put("id", prop("integer", "Optional object ID"))
                .put("operation", prop("string", "bone_humanoid, rig_auto, bone_add, bone_extrude, bone_subdiv, bone_mirror, bone_bind, bone_delete, bone_ik_reach, bone_reset_pose, rig_play, select_bone, set_bone_pose, set_bone_tail"))
                .put("bone_index", prop("integer", "Bone index for select_bone / set_bone_pose / set_bone_tail"))
                .put("rx", prop("number", "Bone pose rot X")).put("ry", prop("number", "Bone pose rot Y")).put("rz", prop("number", "Bone pose rot Z"))
                .put("tx", prop("number", "Bone tail X")).put("ty", prop("number", "Bone tail Y")).put("tz", prop("number", "Bone tail Z"))));
        tools.put(toolDef("animate_control",
            "Control timeline frame, keyframes, playback, easing, onion skin, camera track, and animation presets.",
            new JSONObject()
                .put("id", prop("integer", "Optional object ID"))
                .put("frame", prop("number", "Jump to frame number"))
                .put("operation", prop("string", "set_frame, anim_key_insert, anim_key_delete, anim_key_next, anim_key_prev, anim_play, anim_stop, anim_auto_key, anim_onion, anim_cam_key, anim_cam_track, anim_cycle_ease, anim_cycle_fps, anim_preset_bounce, anim_preset_float, anim_preset_turntable"))));
        tools.put(toolDef("lighting_control",
            "Control studio HDRI environments, exposure/IBL/AO, add lights, and adjust individual lights.",
            new JSONObject()
                .put("operation", prop("string", "light_env_studio, light_env_sunset, light_env_night, light_env_clay, light_env_cycle, light_exp_up, light_exp_down, light_ibl_up, light_ibl_down, light_ao_toggle, light_sun_rot, light_reset, add_light_sun, add_light_point, add_light_spot, add_light_area, render_bg_toggle, render_clay_toggle, render_wire_toggle, render_grid_toggle, toggle_light, cycle_color, step_intensity"))
                .put("light_id", prop("integer", "Light ID (for toggle_light, cycle_color, step_intensity)"))
                .put("delta", prop("number", "Intensity delta for step_intensity"))));

        // 6. History, I/O, Raw Action, Batch Execute
        tools.put(toolDef("history", "Undo or redo scene edits.",
            new JSONObject()
                .put("operation", prop("string", "undo or redo"))
                .put("steps", prop("integer", "Number of steps 1..10 (default 1)"))));
        tools.put(toolDef("import_3d_model", "Import a 3D model (.obj, .glb, .gltf, .fbx, .stl, .ply, .dae, .off, .usda) from base64.",
            new JSONObject()
                .put("filename", prop("string", "Filename with extension, e.g. robot.glb"))
                .put("base64_data", prop("string", "Base64-encoded file bytes"))
                .put("auto_fit", prop("boolean", "Normalize scale & rest on y=0 (optional)"))));
        tools.put(toolDef("export_3d_model", "Export the current 3D scene to obj, glb, fbx, stl, or usda.",
            new JSONObject().put("format", prop("string", "Format: obj, glb, fbx, stl, usda"))));
        tools.put(toolDef("run_action", "Execute any raw ForgeMesh Studio action ID directly.",
            new JSONObject().put("action", prop("string", "Raw action ID"))));
        tools.put(toolDef("batch_execute",
            "Execute up to 40 MCP tool steps in ONE fast round-trip, with an optional final 'quad' or 'single' PNG screenshot so you can build and visually inspect a whole model in a single call.",
            new JSONObject()
                .put("steps", prop("array", "Ordered array of { tool: string, arguments: object }"))
                .put("screenshot", prop("string", "Optional final screenshot mode: 'quad' (4-view) or 'single'"))
                .put("step_delay_ms", prop("integer", "Optional delay 0..500 ms between steps to watch live build-up"))));

        try {
            String rawExtra = runOnMain(() -> NativeBridge.execJson("{\"cmd\":\"mcp_extra_tools\"}"));
            JSONObject extraObj = new JSONObject(rawExtra);
            JSONArray extraArr = extraObj.optJSONArray("tools");
            if (extraArr != null) {
                for (int i = 0; i < extraArr.length(); i++) {
                    tools.put(extraArr.getJSONObject(i));
                }
            }
        } catch (Throwable ignored) {}

        return tools;
    }

    // ==================== HELPERS ====================

    private static String mapPrimitiveAction(String prim) {
        switch (prim) {
            case "sphere":
            case "uv_sphere": return "add_uv_sphere";
            case "gear":
            case "cad_gear": return "cad_gear";
            case "tube":
            case "cad_tube": return "cad_tube";
            case "brick":
            case "stud_brick": return "stud_brick";
            default: return prim.startsWith("add_") ? prim : "add_" + prim;
        }
    }

    private static boolean hasTransformArgs(JSONObject args) {
        return args.has("px") || args.has("py") || args.has("pz")
            || args.has("rx") || args.has("ry") || args.has("rz")
            || args.has("sx") || args.has("sy") || args.has("sz");
    }

    private static boolean hasMaterialArgs(JSONObject args) {
        return args.has("r") || args.has("g") || args.has("b")
            || args.has("metallic") || args.has("roughness");
    }

    private static String pickGizmoToolForArgs(JSONObject args) {
        if (args.has("px") || args.has("py") || args.has("pz") || args.has("position")) return "move";
        if (args.has("rx") || args.has("ry") || args.has("rz") || args.has("rotation")) return "rotate";
        if (args.has("sx") || args.has("sy") || args.has("sz") || args.has("scale")) return "scale";
        return "move";
    }

    private static float[] readObjectTransform(long oid) {
        try {
            JSONObject h = new JSONObject(NativeBridge.getSceneHierarchyJson());
            JSONArray objs = h.optJSONArray("objects");
            if (objs != null) {
                for (int i = 0; i < objs.length(); i++) {
                    JSONObject o = objs.getJSONObject(i);
                    if (o.optLong("id", 0) == oid) {
                        JSONArray p = o.optJSONArray("pos");
                        JSONArray r = o.optJSONArray("rot");
                        JSONArray s = o.optJSONArray("scale");
                        return new float[] {
                            p != null ? (float) p.optDouble(0, 0) : 0f,
                            p != null ? (float) p.optDouble(1, 0) : 0f,
                            p != null ? (float) p.optDouble(2, 0) : 0f,
                            r != null ? (float) r.optDouble(0, 0) : 0f,
                            r != null ? (float) r.optDouble(1, 0) : 0f,
                            r != null ? (float) r.optDouble(2, 0) : 0f,
                            s != null ? (float) s.optDouble(0, 1) : 1f,
                            s != null ? (float) s.optDouble(1, 1) : 1f,
                            s != null ? (float) s.optDouble(2, 1) : 1f
                        };
                    }
                }
            }
        } catch (Exception ignored) {}
        return null;
    }

    private static void aiFocusOnMain(long id, String tool, boolean popIn, float[] fromTx) {
        try {
            JSONObject req = new JSONObject();
            req.put("cmd", "ai_focus");
            req.put("id", id);
            req.put("tool", tool);
            req.put("pop_in", popIn);
            req.put("duration", popIn ? 0.16 : 0.18);
            if (fromTx != null && fromTx.length >= 9) {
                req.put("from_pos", new JSONArray().put(fromTx[0]).put(fromTx[1]).put(fromTx[2]));
                req.put("from_rot", new JSONArray().put(fromTx[3]).put(fromTx[4]).put(fromTx[5]));
                req.put("from_scale", new JSONArray().put(fromTx[6]).put(fromTx[7]).put(fromTx[8]));
            }
            NativeBridge.execJson(req.toString());
        } catch (Exception ignored) {}
    }

    private void flushTweensOnMain() {
        try {
            runOnMain(() -> NativeBridge.execJson("{\"cmd\":\"flush_tweens\"}"));
        } catch (Exception ignored) {}
    }

    private static String describeAiStep(String tool, JSONObject args) {
        String name = args != null ? args.optString("name", "") : "";
        switch (tool) {
            case "add_primitive":
                return "Creating " + (!name.isEmpty() ? name : args.optString("type", "mesh"));
            case "create_mesh":
            case "create_loft":
            case "create_lathe":
            case "create_sweep":
            case "create_extrude_2d":
            case "create_sdf_sculpt":
                return "Building " + (!name.isEmpty() ? name : tool.replace("create_", ""));
            case "edit_object":
            case "set_transform":
                return "Transforming " + (!name.isEmpty() ? name : ("#" + args.optLong("id", 0)));
            case "set_material":
            case "set_material_ex":
                return "Shading #" + args.optLong("id", 0);
            case "paint_uv":
            case "set_texture_image":
                return "Painting UV Texture";
            case "animate_control":
                return args.has("frame") ? ("Keyframing f=" + Math.round((float) args.optDouble("frame", 1))) : "Animating";
            case "add_camera":
                return "Placing Camera";
            case "add_light":
                return "Placing Light";
            case "boolean_op":
                return "Boolean " + args.optString("op", "op");
            case "modifier_stack":
            case "modifier":
                return "Modifier " + args.optString("type", "");
            default:
                return tool;
        }
    }

    private static void applyTransformArgs(long oid, JSONObject args) {
        NativeBridge.setTransform(oid,
            (float) args.optDouble("px", 0.0), (float) args.optDouble("py", 0.0), (float) args.optDouble("pz", 0.0),
            (float) args.optDouble("rx", 0.0), (float) args.optDouble("ry", 0.0), (float) args.optDouble("rz", 0.0),
            (float) args.optDouble("sx", 1.0), (float) args.optDouble("sy", 1.0), (float) args.optDouble("sz", 1.0));
    }

    private static void applyMaterialArgs(long oid, JSONObject args) {
        NativeBridge.setMaterial(oid,
            (float) args.optDouble("r", 0.8), (float) args.optDouble("g", 0.8), (float) args.optDouble("b", 0.8),
            (float) args.optDouble("metallic", 0.0), (float) args.optDouble("roughness", 0.45));
    }

    private String clearSceneOnMain() {
        int removed = 0;
        try {
            JSONObject h = new JSONObject(NativeBridge.getSceneHierarchyJson());
            JSONArray objs = h.optJSONArray("objects");
            if (objs != null) {
                for (int i = objs.length() - 1; i >= 0; i--) {
                    long oid = objs.getJSONObject(i).optLong("id", 0);
                    if (oid > 0) {
                        NativeBridge.selectObject(oid);
                        NativeBridge.dispatchAction("delete_obj");
                        removed++;
                    }
                }
            }
        } catch (Exception ignored) {}
        return "Cleared " + removed + " objects";
    }

    private long findNewestObjectId() {
        try {
            JSONObject h = new JSONObject(NativeBridge.getSceneHierarchyJson());
            JSONArray objs = h.optJSONArray("objects");
            if (objs != null && objs.length() > 0) {
                return objs.getJSONObject(objs.length() - 1).optLong("id", 0);
            }
        } catch (Exception ignored) {}
        return 0;
    }

    private JSONObject spawnNativeMeshObj(String objName, String objText, JSONObject args) throws Exception {
        byte[] bytes = objText.getBytes(StandardCharsets.UTF_8);
        boolean hasMat = hasMaterialArgs(args);
        boolean smooth = args.optBoolean("smooth", false);
        String msg = runOnMain(() -> {
            String r = NativeBridge.importModel(objName + ".obj", bytes, false);
            if (r != null && r.startsWith("ERR:")) return r;
            long newId = findNewestObjectId();
            if (newId > 0) {
                NativeBridge.selectObject(newId);
                NativeBridge.renameObject(newId, objName);
                if (hasMat) applyMaterialArgs(newId, args);
                if (smooth) NativeBridge.dispatchAction("shade_smooth");
            }
            host.onSceneMutated("MCP: Created " + objName);
            return "Created " + objName + (newId > 0 ? " (id=" + newId + ")" : "") + " [" + r + "]";
        });
        return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
    }

    private static JSONObject normalizeNativeArgs(String cmd, JSONObject args) throws Exception {
        JSONObject req = new JSONObject(args.toString());
        req.put("cmd", cmd);
        if (!req.has("position") && (args.has("px") || args.has("py") || args.has("pz"))) {
            req.put("position", new JSONArray()
                .put(args.optDouble("px", 0.0)).put(args.optDouble("py", 0.0)).put(args.optDouble("pz", 0.0)));
        }
        if (!req.has("rotation") && (args.has("rx") || args.has("ry") || args.has("rz"))) {
            req.put("rotation", new JSONArray()
                .put(args.optDouble("rx", 0.0)).put(args.optDouble("ry", 0.0)).put(args.optDouble("rz", 0.0)));
        }
        if (!req.has("scale") && (args.has("sx") || args.has("sy") || args.has("sz"))) {
            req.put("scale", new JSONArray()
                .put(args.optDouble("sx", 1.0)).put(args.optDouble("sy", 1.0)).put(args.optDouble("sz", 1.0)));
        }
        if (!req.has("color") && (args.has("r") || args.has("g") || args.has("b"))) {
            req.put("color", new JSONArray()
                .put(args.optDouble("r", 0.8)).put(args.optDouble("g", 0.8)).put(args.optDouble("b", 0.8)));
        }
        if (!req.has("smooth_shaded") && args.has("smooth")) {
            req.put("smooth_shaded", args.optBoolean("smooth", false));
        }
        return req;
    }

    private JSONObject execNativeJson(String cmd, JSONObject args) throws Exception {
        JSONObject req = normalizeNativeArgs(cmd, args);
        String payload = req.toString();
        String raw = runOnMain(() -> {
            String r = NativeBridge.execJson(payload);
            if (liveWatchEnabled) {
                host.onAiStepStatus("AI: " + describeAiStep(cmd, args));
            }
            host.onSceneMutated(liveWatchEnabled ? null : "MCP: " + cmd);
            return r;
        });
        boolean isErr = raw == null || !raw.contains("\"ok\":true");
        return textToolResult(raw != null ? raw : "{\"ok\":false,\"error\":\"null response\"}", isErr);
    }

    private static JSONObject prop(String type, String desc) throws Exception {
        return new JSONObject().put("type", type).put("description", desc);
    }

    private static JSONObject toolDef(String name, String desc, JSONObject props) throws Exception {
        JSONObject schema = new JSONObject().put("type", "object").put("properties", props);
        return new JSONObject().put("name", name).put("description", desc).put("inputSchema", schema);
    }

    private static JSONObject textToolResult(String text, boolean isError) throws Exception {
        JSONArray content = new JSONArray().put(new JSONObject().put("type", "text").put("text", text != null ? text : ""));
        return new JSONObject().put("content", content).put("isError", isError);
    }

    private static JSONObject rpcOk(Object id, JSONObject result) throws Exception {
        JSONObject o = new JSONObject();
        o.put("jsonrpc", "2.0");
        o.put("id", id != null ? id : JSONObject.NULL);
        o.put("result", result);
        return o;
    }

    private static JSONObject rpcError(Object id, int code, String msg) {
        JSONObject o = new JSONObject();
        try {
            o.put("jsonrpc", "2.0");
            o.put("id", id != null ? id : JSONObject.NULL);
            o.put("error", new JSONObject().put("code", code).put("message", msg));
        } catch (Exception ignored) {}
        return o;
    }

    private interface MainTask<T> { T run(); }

    private <T> T runOnMain(MainTask<T> task) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return task.run();
        }
        CountDownLatch latch = new CountDownLatch(1);
        AtomicReference<T> ref = new AtomicReference<>();
        mainHandler.post(() -> {
            try {
                ref.set(task.run());
            } finally {
                latch.countDown();
            }
        });
        try {
            latch.await(25, TimeUnit.SECONDS);
        } catch (InterruptedException ignored) {}
        return ref.get();
    }

    private static String readAll(InputStream is) throws Exception {
        ByteArrayOutputStream bos = new ByteArrayOutputStream();
        byte[] buf = new byte[4096];
        int n;
        while ((n = is.read(buf)) > 0) bos.write(buf, 0, n);
        return new String(bos.toByteArray(), StandardCharsets.UTF_8);
    }
}
