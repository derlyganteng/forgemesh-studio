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
 * Implements Ro-Studio-style Streamable HTTP MCP (2025-06-18 / 2025-03-26 / 2024-11-05):
 * - Remote Tunnel: connects to built-in Cloudflare Worker at
 *   https://forgemesh-studio.od8684688.workers.dev/bridge/<TOKEN>/(register|poll|reply|disconnect)
 *   so external clients connect via:
 *     - https://forgemesh-studio.od8684688.workers.dev/<TOKEN>
 *     - https://forgemesh-studio.od8684688.workers.dev/api/mcp/<TOKEN>
 *     - ChatGPT Custom GPT OpenAPI: https://forgemesh-studio.od8684688.workers.dev/api/gpt/openapi.json
 * - Local MCP Server: optional 127.0.0.1:8765 Streamable HTTP server with Mcp-Session-Id,
 *   MCP-Protocol-Version, DELETE session teardown, and Bearer / path token auth.
 */
public final class McpBridgeService {

    public interface HostCallback {
        void onSceneMutated(String toastMsg);
        void onTunnelStateChanged(String statusLabel, boolean remoteConnected, boolean localRunning);
        boolean getAutoFitImports();
    }

    public static final String DEFAULT_WORKER_BASE = "https://forgemesh-studio.od8684688.workers.dev";
    public static final int LOCAL_MCP_PORT = 8765;
    public static final String APP_VERSION = "3.2.0";
    private static final String[] PROTOCOL_VERSIONS = { "2025-06-18", "2025-03-26", "2024-11-05" };
    private static final long CLIENT_IDLE_MS = 10L * 60L * 1000L;
    private static final long REGISTER_REFRESH_MS = 15L * 60L * 1000L;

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
            s.setSoTimeout(15000);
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

        // Notifications have no response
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
                    res.put("instructions",
                        "Connected live to ForgeMesh Studio on Android. Use get_scene_info to inspect objects, "
                        + "add_primitive/set_transform/set_material/run_action to edit the 3D scene, "
                        + "import_3d_model/export_3d_model for 3D files, and render_snapshot to view the viewport.");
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
                String gpu = runOnMain(() -> NativeBridge.wgpuBackendInfo());
                out.put("gpu_backend", gpu != null ? gpu : "unknown");
                return textToolResult(out.toString(2), false);
            }
            case "add_primitive": {
                String prim = args.optString("type", "cube").toLowerCase(Locale.US);
                String actionId;
                switch (prim) {
                    case "sphere":
                    case "uv_sphere": actionId = "add_uv_sphere"; break;
                    case "gear":
                    case "cad_gear": actionId = "cad_gear"; break;
                    case "tube":
                    case "cad_tube": actionId = "cad_tube"; break;
                    case "brick":
                    case "stud_brick": actionId = "stud_brick"; break;
                    default: actionId = "add_" + prim; break;
                }
                String customName = args.optString("name", "");
                boolean hasTransform = args.has("px") || args.has("py") || args.has("pz")
                    || args.has("rx") || args.has("ry") || args.has("rz")
                    || args.has("sx") || args.has("sy") || args.has("sz");
                boolean hasMat = args.has("r") || args.has("g") || args.has("b")
                    || args.has("metallic") || args.has("roughness");
                boolean smooth = args.optBoolean("smooth", false);
                String msg = runOnMain(() -> {
                    String r = NativeBridge.dispatchAction(actionId);
                    if (r != null && r.startsWith("ERR:")) return r;
                    long newId = findNewestObjectId();
                    if (newId > 0) {
                        NativeBridge.selectObject(newId);
                        if (!customName.isEmpty()) NativeBridge.renameObject(newId, customName);
                        if (hasTransform) {
                            NativeBridge.setTransform(newId,
                                (float) args.optDouble("px", 0.0), (float) args.optDouble("py", 0.0), (float) args.optDouble("pz", 0.0),
                                (float) args.optDouble("rx", 0.0), (float) args.optDouble("ry", 0.0), (float) args.optDouble("rz", 0.0),
                                (float) args.optDouble("sx", 1.0), (float) args.optDouble("sy", 1.0), (float) args.optDouble("sz", 1.0));
                        }
                        if (hasMat) {
                            NativeBridge.setMaterial(newId,
                                (float) args.optDouble("r", 0.8), (float) args.optDouble("g", 0.8), (float) args.optDouble("b", 0.8),
                                (float) args.optDouble("metallic", 0.0), (float) args.optDouble("roughness", 0.45));
                        }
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
                        // Accept 0-based indices from JSON and emit 1-based OBJ indices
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
            case "clear_scene": {
                String msg = runOnMain(() -> {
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
                    host.onSceneMutated("MCP: Cleared " + removed + " objects");
                    return "Cleared " + removed + " objects";
                });
                return textToolResult(msg, false);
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
                String preset = args.optString("preset", "").toLowerCase(Locale.US);
                float dx = (float) args.optDouble("yaw", 0.0);
                float dy = (float) args.optDouble("pitch", 0.0);
                float zoom = (float) args.optDouble("zoom", 0.0);
                String msg = runOnMain(() -> {
                    if (!preset.isEmpty()) {
                        String r;
                        if ("side".equals(preset) || "right".equals(preset)) {
                            r = NativeBridge.dispatchAction("cam_right");
                        } else if ("top".equals(preset)) {
                            r = NativeBridge.dispatchAction("cam_top");
                        } else if ("front".equals(preset)) {
                            r = NativeBridge.dispatchAction("cam_front");
                        } else {
                            NativeBridge.dispatchAction("cam_front");
                            NativeBridge.orbitCamera(35.0f, -20.0f, 0.0f);
                            r = "Isometric View";
                        }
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
        tools.put(toolDef("get_session_info", "Get ForgeMesh Studio app version, active MCP clients, and tunnel URLs.", new JSONObject()));
        tools.put(toolDef("add_primitive", "Add a 3D primitive mesh to the scene with optional inline name, transform, and PBR material.",
            new JSONObject()
                .put("type", prop("string", "Primitive: cube, sphere, cylinder, cone, torus, plane, circle, icosphere, grid, monkey, gear, tube, stud_brick"))
                .put("name", prop("string", "Optional object name"))
                .put("px", prop("number", "Pos X")).put("py", prop("number", "Pos Y")).put("pz", prop("number", "Pos Z"))
                .put("rx", prop("number", "Rot X deg")).put("ry", prop("number", "Rot Y deg")).put("rz", prop("number", "Rot Z deg"))
                .put("sx", prop("number", "Scale X")).put("sy", prop("number", "Scale Y")).put("sz", prop("number", "Scale Z"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))
                .put("smooth", prop("boolean", "Enable smooth shading"))));
        tools.put(toolDef("create_mesh", "Natively construct a custom 3D mesh inside ForgeMesh Studio from JSON vertices and 0-based face indices with optional PBR material.",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("vertices", prop("array", "Array of [x, y, z] vertex coordinates"))
                .put("faces", prop("array", "Array of [i, j, k] 0-based triangle/quad vertex indices"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))
                .put("smooth", prop("boolean", "Enable smooth shading"))));
        tools.put(toolDef("create_loft", "Natively loft a closed 3D mesh inside ForgeMesh Studio from cross-section rings (ideal for blades, handles, limbs, pipes) with optional PBR material.",
            new JSONObject()
                .put("name", prop("string", "Object name"))
                .put("rings", prop("array", "Array of rings, each ring is an array of [x, y, z] points of equal length"))
                .put("cap_start", prop("boolean", "Cap first ring (default true)"))
                .put("cap_end", prop("boolean", "Cap last ring (default true)"))
                .put("r", prop("number", "Red 0..1")).put("g", prop("number", "Green 0..1")).put("b", prop("number", "Blue 0..1"))
                .put("metallic", prop("number", "Metallic 0..1")).put("roughness", prop("number", "Roughness 0..1"))
                .put("smooth", prop("boolean", "Enable smooth shading"))));
        tools.put(toolDef("clear_scene", "Remove all objects from the current 3D scene.", new JSONObject()));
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
        boolean hasMat = args.has("r") || args.has("g") || args.has("b")
            || args.has("metallic") || args.has("roughness");
        boolean smooth = args.optBoolean("smooth", false);
        String msg = runOnMain(() -> {
            String r = NativeBridge.importModel(objName + ".obj", bytes, false);
            if (r != null && r.startsWith("ERR:")) return r;
            long newId = findNewestObjectId();
            if (newId > 0) {
                NativeBridge.selectObject(newId);
                NativeBridge.renameObject(newId, objName);
                if (hasMat) {
                    NativeBridge.setMaterial(newId,
                        (float) args.optDouble("r", 0.8), (float) args.optDouble("g", 0.8), (float) args.optDouble("b", 0.8),
                        (float) args.optDouble("metallic", 0.0), (float) args.optDouble("roughness", 0.45));
                }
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
