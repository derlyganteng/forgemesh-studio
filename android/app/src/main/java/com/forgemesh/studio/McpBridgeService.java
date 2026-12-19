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
    }

    public static final String DEFAULT_WORKER_BASE = "https://forgemesh-studio.od8684688.workers.dev";
    public static final int LOCAL_MCP_PORT = 8765;
    public static final String APP_VERSION = "3.3.0";
    private static final String[] PROTOCOL_VERSIONS = { "2025-06-18", "2025-03-26", "2024-11-05" };
    private static final long CLIENT_IDLE_MS = 10L * 60L * 1000L;
    private static final long REGISTER_REFRESH_MS = 15L * 60L * 1000L;

    private static final String AI_INSTRUCTIONS =
        "Connected live to ForgeMesh Studio on Android — a full native 3D modeling, sculpting, UV, rigging, "
        + "animation, and PBR studio. You have full human-level control over every tool:\n"
        + "1. EFFICIENCY: Use `batch_execute` to run multiple modeling/transform/material steps in ONE round-trip "
        + "and set `screenshot: \"quad\"` (or \"single\") on `batch_execute` to immediately inspect your result.\n"
        + "2. VISUAL FEEDBACK: Call `screenshot` (mode=\"quad\" gives a 4-view Front/Side/Top/3D sheet; mode=\"single\" "
        + "captures the current camera view) after major edits so you can see proportions, alignment, and materials.\n"
        + "3. NATIVE CREATION: Use `create_loft` for smooth curved/organic parts (blades, handles, limbs, armor), "
        + "`create_mesh` for exact custom topology, `add_primitive` (with inline transform + PBR material) for parametric "
        + "bases, `mesh_edit` for poly/deform/modifier/retopo/boolean ops, and `viewport_stroke` to sculpt, knife-cut, "
        + "vertex-paint, or place voxels just like a human.";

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
                    }
                    host.onSceneMutated("MCP: " + r);
                    return r + (newId > 0 ? " (id=" + newId + ")" : "");
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "create_mesh": {
                String objName = args.optString("name", "CustomMesh");
                JSONArray verts = args.optJSONArray("vertices");
                JSONArray faces = args.optJSONArray("faces");
                if (verts == null || verts.length() < 3 || faces == null || faces.length() < 1) {
                    return textToolResult("ERR: vertices (>=3) and faces (>=1) arrays are required", true);
                }
                StringBuilder obj = new StringBuilder();
                obj.append("o ").append(objName.replaceAll("[^A-Za-z0-9_.-]", "_")).append('\n');
                for (int i = 0; i < verts.length(); i++) {
                    JSONArray v = verts.optJSONArray(i);
                    if (v == null || v.length() < 3) continue;
                    obj.append(String.format(Locale.US, "v %.5f %.5f %.5f\n",
                        v.optDouble(0, 0.0), v.optDouble(1, 0.0), v.optDouble(2, 0.0)));
                }
                for (int i = 0; i < faces.length(); i++) {
                    JSONArray f = faces.optJSONArray(i);
                    if (f == null || f.length() < 3) continue;
                    obj.append("f");
                    for (int k = 0; k < f.length(); k++) {
                        obj.append(' ').append(f.optInt(k, 0) + 1);
                    }
                    obj.append('\n');
                }
                return spawnNativeMeshObj(objName, obj.toString(), args);
            }
            case "create_loft": {
                String objName = args.optString("name", "LoftMesh");
                JSONArray rings = args.optJSONArray("rings");
                if (rings == null || rings.length() < 2) {
                    return textToolResult("ERR: rings array with >= 2 cross-section rings is required", true);
                }
                int nRings = rings.length();
                JSONArray firstRing = rings.optJSONArray(0);
                if (firstRing == null || firstRing.length() < 3) {
                    return textToolResult("ERR: each ring needs >= 3 [x,y,z] points", true);
                }
                int m = firstRing.length();
                boolean capStart = args.optBoolean("cap_start", true);
                boolean capEnd = args.optBoolean("cap_end", true);
                StringBuilder obj = new StringBuilder();
                obj.append("o ").append(objName.replaceAll("[^A-Za-z0-9_.-]", "_")).append('\n');
                int vCount = 0;
                for (int r = 0; r < nRings; r++) {
                    JSONArray ring = rings.optJSONArray(r);
                    if (ring == null || ring.length() != m) {
                        return textToolResult("ERR: all rings must have the same point count (" + m + ")", true);
                    }
                    for (int j = 0; j < m; j++) {
                        JSONArray p = ring.optJSONArray(j);
                        obj.append(String.format(Locale.US, "v %.5f %.5f %.5f\n",
                            p.optDouble(0, 0.0), p.optDouble(1, 0.0), p.optDouble(2, 0.0)));
                        vCount++;
                    }
                }
                for (int r = 0; r < nRings - 1; r++) {
                    for (int j = 0; j < m; j++) {
                        int jn = (j + 1) % m;
                        int a = r * m + j + 1;
                        int b = r * m + jn + 1;
                        int c = (r + 1) * m + jn + 1;
                        int d = (r + 1) * m + j + 1;
                        obj.append("f ").append(a).append(' ').append(b).append(' ').append(c).append('\n');
                        obj.append("f ").append(a).append(' ').append(c).append(' ').append(d).append('\n');
                    }
                }
                if (capStart) {
                    double cx = 0, cy = 0, cz = 0;
                    for (int j = 0; j < m; j++) {
                        JSONArray p = firstRing.optJSONArray(j);
                        cx += p.optDouble(0, 0.0); cy += p.optDouble(1, 0.0); cz += p.optDouble(2, 0.0);
                    }
                    obj.append(String.format(Locale.US, "v %.5f %.5f %.5f\n", cx / m, cy / m, cz / m));
                    int ci = ++vCount;
                    for (int j = 0; j < m; j++) {
                        int jn = (j + 1) % m;
                        obj.append("f ").append(ci).append(' ').append(jn + 1).append(' ').append(j + 1).append('\n');
                    }
                }
                if (capEnd) {
                    JSONArray lastRing = rings.optJSONArray(nRings - 1);
                    double cx = 0, cy = 0, cz = 0;
                    for (int j = 0; j < m; j++) {
                        JSONArray p = lastRing.optJSONArray(j);
                        cx += p.optDouble(0, 0.0); cy += p.optDouble(1, 0.0); cz += p.optDouble(2, 0.0);
                    }
                    obj.append(String.format(Locale.US, "v %.5f %.5f %.5f\n", cx / m, cy / m, cz / m));
                    int ci = ++vCount;
                    int base = (nRings - 1) * m;
                    for (int j = 0; j < m; j++) {
                        int jn = (j + 1) % m;
                        obj.append("f ").append(ci).append(' ').append(base + j + 1).append(' ').append(base + jn + 1).append('\n');
                    }
                }
                return spawnNativeMeshObj(objName, obj.toString(), args);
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
                                if (args.has("name")) { NativeBridge.renameObject(oid, args.optString("name")); sb.append("renamed "); }
                                if (hasTransformArgs(args)) { applyTransformArgs(oid, args); sb.append("transformed "); }
                                if (hasMaterialArgs(args)) { applyMaterialArgs(oid, args); sb.append("material "); }
                                if (args.has("smooth")) {
                                    NativeBridge.dispatchAction(args.optBoolean("smooth") ? "shade_smooth" : "shade_flat");
                                    sb.append("shading ");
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
                JSONArray results = new JSONArray();
                boolean anyErr = false;
                for (int i = 0; i < limit; i++) {
                    JSONObject step = steps.optJSONObject(i);
                    if (step == null) continue;
                    String tName = step.optString("tool", "");
                    if (tName.isEmpty() || "batch_execute".equals(tName)) continue;
                    JSONObject tArgs = step.optJSONObject("arguments");
                    if (tArgs == null) tArgs = new JSONObject();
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
                JSONArray content = new JSONArray();
                content.put(new JSONObject().put("type", "text").put("text", results.toString(2)));

                String snapMode = args.optString("screenshot", "").toLowerCase(Locale.US);
                if ("quad".equals(snapMode) || "single".equals(snapMode)) {
                    JSONObject snapArgs = new JSONObject().put("mode", snapMode);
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
                return textToolResult("Unknown tool: " + name, true);
        }
    }

    private JSONObject captureScreenshot(JSONObject args) throws Exception {
        String mode = args.optString("mode", "quad").toLowerCase(Locale.US);
        String camPreset = args.optString("camera_preset", "").toLowerCase(Locale.US);
        boolean hasOrbit = args.has("yaw") || args.has("pitch") || args.has("zoom");
        String actionId = "single".equals(mode) ? "render_snap" : "render_quad";

        final String[] statsHolder = new String[1];
        byte[] png = runOnMain(() -> {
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
                .put("zoom", prop("number", "Optional zoom delta before snapping"))));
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
            "Natively construct a custom 3D mesh on-device from JSON vertices and 0-based triangle/quad face indices with inline PBR material.",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("vertices", prop("array", "Array of [x,y,z] vertex coordinates"))
                .put("faces", prop("array", "Array of [i,j,k] 0-based vertex index tuples"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))
                .put("smooth", prop("boolean", "Enable smooth shading"))));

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
                .put("screenshot", prop("string", "Optional final screenshot mode: 'quad' (4-view) or 'single'"))));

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
