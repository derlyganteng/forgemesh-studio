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
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Pure-Java Local + Remote MCP Bridge for ForgeMesh Studio (zero external dependencies).
 *
 * - Remote Tunnel: connects to Cloudflare Workers at <workerBaseUrl>/bridge/<TOKEN>/poll & /reply
 *   so external MCP clients can connect via https://forgemesh-studio.workers.dev/<TOKEN>
 * - Local MCP Server: optional 127.0.0.1:8765/<TOKEN> Streamable HTTP JSON-RPC 2.0 server
 */
public final class McpBridgeService {

    public interface HostCallback {
        void onSceneMutated(String toastMsg);
        void onTunnelStateChanged(String statusLabel, boolean remoteConnected, boolean localRunning);
        boolean getAutoFitImports();
    }

    public static final String DEFAULT_WORKER_BASE = "https://forgemesh-studio.od8684688.workers.dev";
    public static final int LOCAL_MCP_PORT = 8765;
    private static final String PROTOCOL_VERSION = "2025-03-26";

    private final HostCallback host;
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private final List<String> recentLogs = new ArrayList<>();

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

    public String getPublicMcpUrl() {
        return normalizeBaseUrl(workerBaseUrl) + "/" + token;
    }

    public String getLocalMcpUrl() {
        return "http://127.0.0.1:" + LOCAL_MCP_PORT + "/" + token;
    }

    public boolean isRemoteConnected() { return remoteConnected; }
    public boolean isRemoteEnabled() { return remoteEnabled; }
    public boolean isLocalEnabled() { return localEnabled; }

    public synchronized List<String> getRecentLogs() {
        return new ArrayList<>(recentLogs);
    }

    private synchronized void pushLog(String entry) {
        String ts = new SimpleDateFormat("HH:mm:ss", Locale.US).format(new Date());
        recentLogs.add(0, "[" + ts + "] " + entry);
        while (recentLogs.size() > 10) recentLogs.remove(recentLogs.size() - 1);
    }

    public void configure(String baseUrl, String authToken, boolean enableRemote, boolean enableLocal) {
        this.workerBaseUrl = normalizeBaseUrl(baseUrl);
        this.token = (authToken == null || authToken.trim().length() < 12) ? generateToken() : authToken.trim();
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
            remoteConnected = false;
            if (remoteThread != null) {
                remoteThread.interrupt();
                remoteThread = null;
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
        final String lbl;
        if (remoteEnabled && remoteConnected) lbl = "ONLINE • REMOTE TUNNEL";
        else if (remoteEnabled) lbl = "CONNECTING TUNNEL...";
        else if (localEnabled) lbl = "LOCAL ONLY (127.0.0.1:" + LOCAL_MCP_PORT + ")";
        else lbl = "OFFLINE";
        final boolean rc = remoteConnected;
        final boolean lr = localEnabled;
        mainHandler.post(() -> host.onTunnelStateChanged(lbl, rc, lr));
    }

    // ==================== REMOTE CLOUDFLARE WORKER TUNNEL ====================

    private void runRemoteTunnelLoop() {
        int backoffMs = 1000;
        while (remoteEnabled && !Thread.currentThread().isInterrupted()) {
            HttpURLConnection conn = null;
            try {
                String pollUrl = normalizeBaseUrl(workerBaseUrl) + "/bridge/" + token + "/poll";
                conn = (HttpURLConnection) new URL(pollUrl).openConnection();
                conn.setRequestMethod("GET");
                conn.setConnectTimeout(10000);
                conn.setReadTimeout(30000);
                conn.setRequestProperty("Accept", "application/json");
                conn.setRequestProperty("User-Agent", "ForgeMeshStudio/3.1");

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
                        JSONObject payload = msg.optJSONObject("payload");
                        if (payload != null) {
                            JSONObject rpcResp = handleJsonRpc(payload);
                            postRemoteReply(reqId, rpcResp);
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

    private void postRemoteReply(String requestId, JSONObject rpcResponse) {
        HttpURLConnection conn = null;
        try {
            String replyUrl = normalizeBaseUrl(workerBaseUrl) + "/bridge/" + token + "/reply";
            conn = (HttpURLConnection) new URL(replyUrl).openConnection();
            conn.setRequestMethod("POST");
            conn.setDoOutput(true);
            conn.setConnectTimeout(10000);
            conn.setReadTimeout(10000);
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
            s.setSoTimeout(10000);
            InputStream in = s.getInputStream();
            OutputStream out = s.getOutputStream();

            BufferedReader br = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8));
            String requestLine = br.readLine();
            if (requestLine == null) return;
            String[] parts = requestLine.split(" ");
            String method = parts.length > 0 ? parts[0] : "GET";
            String path = parts.length > 1 ? parts[1] : "/";

            int contentLen = 0;
            String authHeader = "";
            String line;
            while ((line = br.readLine()) != null && !line.isEmpty()) {
                String lower = line.toLowerCase(Locale.US);
                if (lower.startsWith("content-length:")) {
                    contentLen = Integer.parseInt(line.substring(15).trim());
                } else if (lower.startsWith("authorization:")) {
                    authHeader = line.substring(14).trim();
                }
            }

            if ("OPTIONS".equals(method)) {
                writeHttp(out, 204, "");
                return;
            }

            boolean tokenOk = path.equals("/" + token) || authHeader.equals("Bearer " + token);
            if (!tokenOk) {
                writeHttp(out, 401, rpcError(null, -32000, "Unauthorized: invalid token").toString());
                return;
            }

            if ("GET".equals(method)) {
                JSONObject st = new JSONObject();
                st.put("ok", true);
                st.put("server", "forgemesh-studio-mcp");
                st.put("transport", "local-http");
                writeHttp(out, 200, st.toString());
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
            JSONObject resp = handleJsonRpc(req);
            writeHttp(out, 200, resp.toString());
        } catch (Exception ignored) {}
    }

    private static void writeHttp(OutputStream out, int code, String body) throws Exception {
        byte[] b = body.getBytes(StandardCharsets.UTF_8);
        String statusText = code == 200 ? "OK" : (code == 204 ? "No Content" : "Unauthorized");
        String head = "HTTP/1.1 " + code + " " + statusText + "\r\n"
            + "Content-Type: application/json; charset=utf-8\r\n"
            + "Access-Control-Allow-Origin: *\r\n"
            + "Content-Length: " + b.length + "\r\n"
            + "Connection: close\r\n\r\n";
        out.write(head.getBytes(StandardCharsets.UTF_8));
        if (b.length > 0) out.write(b);
        out.flush();
    }

    // ==================== MCP JSON-RPC 2.0 DISPATCHER ====================

    private JSONObject handleJsonRpc(JSONObject req) {
        Object id = req.opt("id");
        String method = req.optString("method", "");
        JSONObject params = req.optJSONObject("params");
        if (params == null) params = new JSONObject();

        try {
            switch (method) {
                case "initialize": {
                    JSONObject res = new JSONObject();
                    res.put("protocolVersion", PROTOCOL_VERSION);
                    JSONObject caps = new JSONObject();
                    caps.put("tools", new JSONObject().put("listChanged", false));
                    caps.put("resources", new JSONObject().put("subscribe", false).put("listChanged", false));
                    res.put("capabilities", caps);
                    res.put("serverInfo", new JSONObject().put("name", "forgemesh-studio-mcp").put("version", "3.1.0"));
                    return rpcOk(id, res);
                }
                case "ping":
                    return rpcOk(id, new JSONObject());
                case "tools/list":
                    return rpcOk(id, new JSONObject().put("tools", buildToolsList()));
                case "resources/list": {
                    JSONArray resources = new JSONArray();
                    resources.put(new JSONObject()
                        .put("uri", "forgemesh://scene/hierarchy")
                        .put("name", "Current 3D Scene Hierarchy")
                        .put("mimeType", "application/json"));
                    return rpcOk(id, new JSONObject().put("resources", resources));
                }
                case "resources/read": {
                    String uri = params.optString("uri", "");
                    if ("forgemesh://scene/hierarchy".equals(uri)) {
                        String json = runOnMain(() -> NativeBridge.getSceneHierarchyJson());
                        JSONArray contents = new JSONArray().put(new JSONObject()
                            .put("uri", uri)
                            .put("mimeType", "application/json")
                            .put("text", json != null ? json : "{}"));
                        return rpcOk(id, new JSONObject().put("contents", contents));
                    }
                    return rpcError(id, -32602, "Unknown resource URI: " + uri);
                }
                case "tools/call": {
                    String toolName = params.optString("name", "");
                    JSONObject args = params.optJSONObject("arguments");
                    if (args == null) args = new JSONObject();
                    pushLog("MCP -> " + toolName);
                    return rpcOk(id, executeTool(toolName, args));
                }
                default:
                    return rpcError(id, -32601, "Method not found: " + method);
            }
        } catch (Exception e) {
            return rpcError(id, -32603, "Internal error: " + e.getMessage());
        }
    }

    private JSONObject executeTool(String name, JSONObject args) throws Exception {
        switch (name) {
            case "get_scene_info": {
                String info = runOnMain(() -> {
                    try {
                        JSONObject out = new JSONObject();
                        out.put("hierarchy", new JSONObject(NativeBridge.getSceneHierarchyJson()));
                        out.put("lighting", new JSONObject(NativeBridge.getLightingJson()));
                        out.put("gpu_backend", NativeBridge.wgpuBackendInfo());
                        return out.toString(2);
                    } catch (Exception e) {
                        return NativeBridge.getSceneHierarchyJson();
                    }
                });
                return textToolResult(info != null ? info : "{}", false);
            }
            case "add_primitive": {
                String prim = args.optString("type", "cube").toLowerCase(Locale.US);
                String actionId = "add_" + prim;
                String msg = runOnMain(() -> {
                    String r = NativeBridge.dispatchAction(actionId);
                    host.onSceneMutated("MCP: " + r);
                    return r;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "select_object": {
                long oid = args.optLong("id", 0);
                String msg = runOnMain(() -> {
                    int ok = NativeBridge.selectObject(oid);
                    host.onSceneMutated(null);
                    return ok != 0 ? "Selected object #" + oid : "ERR: Object #" + oid + " not found";
                });
                return textToolResult(msg, msg.startsWith("ERR:"));
            }
            case "delete_object": {
                String msg = runOnMain(() -> {
                    String r = NativeBridge.dispatchAction("delete_obj");
                    host.onSceneMutated("MCP: " + r);
                    return r;
                });
                return textToolResult(msg, msg != null && msg.startsWith("ERR:"));
            }
            case "rename_object": {
                long oid = args.optLong("id", 0);
                String newName = args.optString("name", "Object");
                String msg = runOnMain(() -> {
                    int ok = NativeBridge.renameObject(oid, newName);
                    host.onSceneMutated(null);
                    return ok != 0 ? "Renamed object #" + oid + " to " + newName : "ERR: Rename failed";
                });
                return textToolResult(msg, msg.startsWith("ERR:"));
            }
            case "set_transform": {
                long oid = args.optLong("id", 0);
                float px = (float) args.optDouble("px", 0.0);
                float py = (float) args.optDouble("py", 0.0);
                float pz = (float) args.optDouble("pz", 0.0);
                float rx = (float) args.optDouble("rx", 0.0);
                float ry = (float) args.optDouble("ry", 0.0);
                float rz = (float) args.optDouble("rz", 0.0);
                float sx = (float) args.optDouble("sx", 1.0);
                float sy = (float) args.optDouble("sy", 1.0);
                float sz = (float) args.optDouble("sz", 1.0);
                String msg = runOnMain(() -> {
                    int ok = NativeBridge.setTransform(oid, px, py, pz, rx, ry, rz, sx, sy, sz);
                    host.onSceneMutated(null);
                    return ok != 0 ? "Updated transform for #" + oid : "ERR: Object #" + oid + " not found";
                });
                return textToolResult(msg, msg.startsWith("ERR:"));
            }
            case "set_material": {
                long oid = args.optLong("id", 0);
                float r = (float) args.optDouble("r", 0.8);
                float g = (float) args.optDouble("g", 0.8);
                float b = (float) args.optDouble("b", 0.8);
                float metallic = (float) args.optDouble("metallic", 0.0);
                float roughness = (float) args.optDouble("roughness", 0.45);
                String msg = runOnMain(() -> {
                    int ok = NativeBridge.setMaterial(oid, r, g, b, metallic, roughness);
                    host.onSceneMutated(null);
                    return ok != 0 ? "Updated material for #" + oid : "ERR: Object #" + oid + " not found";
                });
                return textToolResult(msg, msg.startsWith("ERR:"));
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
            case "set_camera": {
                String preset = args.optString("preset", "");
                float dx = (float) args.optDouble("yaw", 0.0);
                float dy = (float) args.optDouble("pitch", 0.0);
                float zoom = (float) args.optDouble("zoom", 0.0);
                String msg = runOnMain(() -> {
                    if (!preset.isEmpty()) {
                        String r = NativeBridge.dispatchAction("cam_" + preset.toLowerCase(Locale.US));
                        host.onSceneMutated(null);
                        return r;
                    }
                    NativeBridge.orbitCamera(dx, dy, zoom);
                    host.onSceneMutated(null);
                    return "Camera updated";
                });
                return textToolResult(msg, false);
            }
            case "render_snapshot": {
                String mode = args.optString("mode", "quad").toLowerCase(Locale.US);
                String actionId = "single".equals(mode) ? "render_png" : "render_quad";
                byte[] png = runOnMain(() -> {
                    NativeBridge.dispatchAction(actionId);
                    return NativeBridge.getLastExportBytes();
                });
                if (png == null || png.length == 0) {
                    return textToolResult("ERR: Snapshot render returned empty bytes", true);
                }
                JSONArray content = new JSONArray();
                content.put(new JSONObject()
                    .put("type", "image")
                    .put("data", Base64.encodeToString(png, Base64.NO_WRAP))
                    .put("mimeType", "image/png"));
                return new JSONObject().put("content", content).put("isError", false);
            }
            default:
                return textToolResult("Unknown tool: " + name, true);
        }
    }

    private JSONArray buildToolsList() throws Exception {
        JSONArray tools = new JSONArray();
        tools.put(toolDef("get_scene_info", "Get current 3D scene hierarchy, objects, lighting, and GPU backend.", new JSONObject()));
        tools.put(toolDef("add_primitive", "Add a 3D primitive mesh to the scene.",
            new JSONObject().put("type", prop("string", "Primitive type: cube, sphere, cylinder, cone, torus, plane, icosphere, monkey, capsule, gear"))));
        tools.put(toolDef("select_object", "Select a 3D object by its numeric ID.",
            new JSONObject().put("id", prop("integer", "Object ID from get_scene_info"))));
        tools.put(toolDef("delete_object", "Delete the currently selected 3D object.", new JSONObject()));
        tools.put(toolDef("rename_object", "Rename a 3D object by ID.",
            new JSONObject().put("id", prop("integer", "Object ID")).put("name", prop("string", "New object name"))));
        tools.put(toolDef("set_transform", "Set world position, Euler rotation (degrees), and scale of an object.",
            new JSONObject()
                .put("id", prop("integer", "Object ID"))
                .put("px", prop("number", "Pos X")).put("py", prop("number", "Pos Y")).put("pz", prop("number", "Pos Z"))
                .put("rx", prop("number", "Rot X deg")).put("ry", prop("number", "Rot Y deg")).put("rz", prop("number", "Rot Z deg"))
                .put("sx", prop("number", "Scale X")).put("sy", prop("number", "Scale Y")).put("sz", prop("number", "Scale Z"))));
        tools.put(toolDef("set_material", "Set PBR base color (0..1), metallic, and roughness on an object.",
            new JSONObject()
                .put("id", prop("integer", "Object ID"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))));
        tools.put(toolDef("run_action", "Execute any ForgeMesh Studio modeling, knife, UV, retopo, sculpt, modifier, or shading action.",
            new JSONObject().put("action", prop("string", "Action ID (e.g. extrude_top, bevel, subdivide, shade_smooth, shade_mode_wire, retopo_remesh, uv_smart_project, undo, redo)"))));
        tools.put(toolDef("import_3d_model", "Import a 3D model (.obj, .glb, .gltf, .fbx, .stl, .ply, .dae, .off, .usda) from base64.",
            new JSONObject()
                .put("filename", prop("string", "Filename with extension, e.g. robot.glb"))
                .put("base64_data", prop("string", "Base64-encoded file bytes"))
                .put("auto_fit", prop("boolean", "Normalize scale & rest on y=0 (optional)"))));
        tools.put(toolDef("export_3d_model", "Export the current 3D scene to obj, glb, fbx, stl, or usda.",
            new JSONObject().put("format", prop("string", "Format: obj, glb, fbx, stl, usda"))));
        tools.put(toolDef("set_camera", "Orbit/zoom viewport camera or jump to a preset (front, side, top, iso, reset).",
            new JSONObject()
                .put("preset", prop("string", "Optional preset: front, side, top, iso, reset"))
                .put("yaw", prop("number", "Horizontal orbit delta"))
                .put("pitch", prop("number", "Vertical orbit delta"))
                .put("zoom", prop("number", "Zoom delta"))));
        tools.put(toolDef("render_snapshot", "Render a studio PNG or 4-view orthographic sheet and return it as an image.",
            new JSONObject().put("mode", prop("string", "single or quad (default: quad)"))));
        return tools;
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
            latch.await(15, TimeUnit.SECONDS);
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
